use crate::encoding::{decode_epub_text, encode_epub_text, TextKind};
use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, CONTROLS};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fmt,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

const MIMETYPE: &[u8] = b"application/epub+zip";
const MAX_MEMBER_SIZE: u64 = 128 * 1024 * 1024;
const MAX_TOTAL_SIZE: u64 = 768 * 1024 * 1024;
const MAX_COMPRESSION_RATIO: u64 = 1000;
const MAX_RESIDENT_MEMBER: u64 = 2 * 1024 * 1024;
const MEMBER_COPY_BUFFER: usize = 64 * 1024;
static NEXT_WORKSPACE_ID: AtomicU64 = AtomicU64::new(0);
static NEXT_OUTPUT_ID: AtomicU64 = AtomicU64::new(0);
const URL_PATH_ENCODE_SET: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'<')
    .add(b'>')
    .add(b'`')
    .add(b'#')
    .add(b'?');

/// Storage backing one EPUB member.
///
/// CSS, HTML and small structured XML stay in memory because nearly every task
/// reads and rewrites them: XHTML/HTML, CSS, OPF, NCX, container/encryption XML
/// and SVG. Everything else remains compressed in the input ZIP until a task
/// asks for its bytes, or is appended to one workspace spool file when a task
/// produces new data. A size cap keeps malformed or unexpectedly large XML
/// residents from defeating this policy.
#[derive(Debug, Clone)]
pub(crate) enum MemberStorage {
    Memory(Vec<u8>),
    Zip { index: usize, size: u64 },
    Spool { offset: u64, size: u64 },
}

impl MemberStorage {
    fn size(&self) -> u64 {
        match self {
            Self::Memory(data) => data.len() as u64,
            Self::Zip { size, .. } | Self::Spool { size, .. } => *size,
        }
    }
}

fn image_key(index: usize, crc: u32) -> String {
    format!("{index}-{crc:08x}")
}

pub struct EpubWorkspace {
    members: BTreeMap<String, MemberStorage>,
    pub opf_path: String,
    input_path: Option<PathBuf>,
    input_archive: RefCell<Option<ZipArchive<File>>>,
    spool_file: RefCell<Option<File>>,
    workspace_dir: PathBuf,
}

impl fmt::Debug for EpubWorkspace {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("EpubWorkspace")
            .field("opf_path", &self.opf_path)
            .field("members", &self.member_names())
            .finish()
    }
}

impl Drop for EpubWorkspace {
    fn drop(&mut self) {
        if self.workspace_dir.is_dir() {
            let _ = fs::remove_dir_all(&self.workspace_dir);
        }
    }
}

impl EpubWorkspace {
    /// Match the ZIP writer's default DEFLATE settings without retaining compressed bytes.
    pub(crate) fn deflated_size(data: &[u8]) -> Result<u64, String> {
        let mut stream =
            flate2::write::DeflateEncoder::new(std::io::sink(), flate2::Compression::default());
        for chunk in data.chunks(MEMBER_COPY_BUFFER) {
            stream.write_all(chunk).map_err(|e| e.to_string())?;
        }
        stream.try_finish().map_err(|e| e.to_string())?;
        Ok(stream.total_out())
    }

    /// Loads an EPUB. Only CSS and HTML are decompressed up front; every other
    /// member is read lazily from the input ZIP or spilled to the workspace
    /// spool when modified.
    pub fn load(
        input_path: &Path,
        temp_dir: Option<&Path>,
        log: impl FnMut(String),
    ) -> Result<Self, String> {
        Self::open_archive(input_path, temp_dir, true, log)
    }

    /// Typesetting consumes each spine document once. Keep the source compressed
    /// while building the editable chapter list, including small XHTML and CSS.
    pub(crate) fn open_for_typesetting(input_path: &Path) -> Result<Self, String> {
        Self::open_archive(input_path, None, false, |_| {})
    }

    fn open_archive(
        input_path: &Path,
        temp_dir: Option<&Path>,
        cache_text: bool,
        mut log: impl FnMut(String),
    ) -> Result<Self, String> {
        let file = File::open(input_path)
            .map_err(|error| format!("无法打开 EPUB {}: {error}", input_path.display()))?;
        let mut archive =
            ZipArchive::new(file).map_err(|error| format!("无效 EPUB ZIP: {error}"))?;
        if archive.is_empty() {
            return Err("EPUB 为空".to_string());
        }

        let mut members = BTreeMap::new();
        let mut total_size = 0_u64;
        let mut first_is_mimetype = false;
        let mut mimetype_stored = false;
        for index in 0..archive.len() {
            let mut entry = archive
                .by_index(index)
                .map_err(|error| format!("读取 EPUB 成员失败: {error}"))?;
            let name = decode_zip_member_name(entry.name_raw(), entry.name())?;
            if name == "mimetype" {
                first_is_mimetype = index == 0;
                mimetype_stored = entry.compression() == CompressionMethod::Stored;
            }
            if entry.is_dir() {
                continue;
            }
            if members.contains_key(&name) {
                return Err(format!("EPUB 包含重复成员: {name}"));
            }
            if entry.size() > MAX_MEMBER_SIZE {
                return Err(format!("EPUB 成员过大: {name}"));
            }
            total_size = total_size.saturating_add(entry.size());
            if total_size > MAX_TOTAL_SIZE {
                return Err("EPUB 解压后总大小超过安全限制".to_string());
            }
            if entry.size() > 0
                && (entry.compressed_size() == 0
                    || entry.size() / entry.compressed_size() > MAX_COMPRESSION_RATIO)
            {
                return Err(format!("EPUB 成员压缩比异常: {name}"));
            }
            let storage = if cache_text && is_in_memory_member(&name, entry.size()) {
                let mut data = Vec::with_capacity(entry.size() as usize);
                entry
                    .read_to_end(&mut data)
                    .map_err(|error| format!("读取 EPUB 成员 {name} 失败: {error}"))?;
                MemberStorage::Memory(data)
            } else {
                MemberStorage::Zip {
                    index,
                    size: entry.size(),
                }
            };
            members.insert(name, storage);
        }

        if !first_is_mimetype || !mimetype_stored {
            log("输入 EPUB 的 mimetype 不是未压缩的首个 ZIP 成员；本次允许兼容读取，输出时将自动规范化。".to_string());
        }
        let workspace_dir = workspace_directory(temp_dir);
        let mut workspace = Self {
            members,
            opf_path: String::new(),
            input_path: Some(input_path.to_path_buf()),
            input_archive: RefCell::new(Some(archive)),
            spool_file: RefCell::new(None),
            workspace_dir,
        };
        if workspace.read_member("mimetype")?.as_slice() != MIMETYPE {
            return Err("EPUB mimetype 缺失或内容不正确".to_string());
        }
        let container = workspace.read_member("META-INF/container.xml")?;
        let opf_path = find_opf_path(&container, |name| workspace.contains_member(name))?;
        workspace.opf_path = opf_path;
        Ok(workspace)
    }

    pub(crate) fn empty(temp_dir: Option<&Path>) -> Self {
        Self {
            members: Default::default(),
            opf_path: "book.opf".into(),
            input_path: None,
            input_archive: RefCell::new(None),
            spool_file: RefCell::new(None),
            workspace_dir: workspace_directory(temp_dir),
        }
    }
    pub(crate) fn trial_size(
        &mut self,
        mut image_size: impl FnMut(usize, u64),
    ) -> Result<u64, String> {
        self.mark_generated_by_tool()?;
        fs::create_dir_all(&self.workspace_dir).map_err(|e| e.to_string())?;
        let path = self.workspace_dir.join("trial.epub");
        let file = OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| e.to_string())?;
        let file = self.write_archive(file)?;
        let size = file.metadata().map_err(|e| e.to_string())?.len();
        {
            let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
            for index in 0..archive.len() {
                let entry = archive.by_index_raw(index).map_err(|e| e.to_string())?;
                if let Some(i) = entry
                    .name()
                    .strip_prefix("img")
                    .and_then(|s| s.split_once('.'))
                    .and_then(|(id, _)| id.parse().ok())
                {
                    image_size(i, entry.compressed_size());
                }
            }
        }
        fs::remove_file(path).map_err(|e| e.to_string())?;
        Ok(size)
    }

    /// Keep the current best trial without retaining a second set of pages in RAM.
    pub(crate) fn spool_resident_members(&mut self) -> Result<(), String> {
        for name in self.member_names() {
            if let Some(MemberStorage::Memory(data)) = self.members.get(&name) {
                let storage = self.spill_member(data)?;
                self.members.insert(name, storage);
            }
        }
        Ok(())
    }
    #[cfg(test)]
    pub(crate) fn from_members(members: BTreeMap<String, Vec<u8>>, opf_path: String) -> Self {
        Self {
            members: members
                .into_iter()
                .map(|(name, data)| (name, MemberStorage::Memory(data)))
                .collect(),
            opf_path,
            input_path: None,
            input_archive: RefCell::new(None),
            spool_file: RefCell::new(None),
            workspace_dir: workspace_directory(None),
        }
    }

    pub fn member_names(&self) -> Vec<String> {
        self.members.keys().cloned().collect()
    }

    pub fn contains_member(&self, name: &str) -> bool {
        self.members.contains_key(name)
    }

    pub fn read_member(&self, name: &str) -> Result<Vec<u8>, String> {
        let storage = self
            .members
            .get(name)
            .ok_or_else(|| format!("EPUB 缺少成员: {name}"))?;
        self.read_storage(name, storage)
    }

    pub fn with_member_bytes<T>(
        &self,
        name: &str,
        read: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        let storage = self
            .members
            .get(name)
            .ok_or_else(|| format!("EPUB 缺少成员: {name}"))?;
        match storage {
            MemberStorage::Memory(data) => read(data),
            _ => {
                let data = self.read_storage(name, storage)?;
                read(&data)
            }
        }
    }

    pub fn insert_member(&mut self, name: String, data: Vec<u8>) -> Result<(), String> {
        let storage = self.member_storage(&name, data)?;
        self.members.insert(name, storage);
        Ok(())
    }

    /// Chooses the same resident/spool policy used by [`Self::insert_member`]
    /// without mutating the member map. Rewrite tasks build their complete
    /// output map first, and bypassing this policy left multi-megabyte
    /// rewritten chapters resident until the whole EPUB was written.
    pub(crate) fn member_storage(
        &self,
        name: &str,
        data: Vec<u8>,
    ) -> Result<MemberStorage, String> {
        if is_in_memory_member(name, data.len() as u64) {
            Ok(MemberStorage::Memory(data))
        } else {
            self.spill_member(&data)
        }
    }

    pub(crate) fn take_member_storage(&mut self, name: &str) -> Option<MemberStorage> {
        self.members.remove(name)
    }

    pub(crate) fn replace_members(&mut self, members: BTreeMap<String, MemberStorage>) {
        self.members = members;
    }

    #[cfg(test)]
    pub fn members_size(&self) -> u64 {
        self.members.values().map(MemberStorage::size).sum()
    }

    #[cfg(test)]
    pub(crate) fn member_storage_for_test(&self, name: &str) -> Option<&MemberStorage> {
        self.members.get(name)
    }

    pub fn write(&self, output_path: &Path) -> Result<(), String> {
        let parent = output_path
            .parent()
            .ok_or_else(|| format!("输出路径没有父目录: {}", output_path.display()))?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("创建输出目录 {} 失败: {error}", parent.display()))?;
        if output_path.exists() && !output_path.is_file() {
            return Err(format!(
                "输出路径已存在且不是文件: {}",
                output_path.display()
            ));
        }
        let (temporary, file) = create_temporary_output(parent)?;
        let result = (|| -> Result<(), String> {
            let file = self.write_archive(file)?;
            file.sync_all()
                .map_err(|error| format!("同步临时 EPUB 失败 {}: {error}", temporary.display()))?;
            drop(file);
            // Both paths share a directory, so renaming can replace the old file in one step.
            fs::rename(&temporary, output_path).map_err(|error| {
                format!("替换 EPUB 输出文件失败 {}: {error}", output_path.display())
            })?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    }

    fn write_archive(&self, file: File) -> Result<File, String> {
        let mut archive = ZipWriter::new(file);
        archive
            .start_file::<_, ()>(
                "mimetype",
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )
            .map_err(|error| format!("写入 EPUB mimetype 失败: {error}"))?;
        archive
            .write_all(MIMETYPE)
            .map_err(|error| format!("写入 EPUB mimetype 内容失败: {error}"))?;
        for (name, storage) in &self.members {
            if name == "mimetype" {
                continue;
            }
            archive
                .start_file::<_, ()>(
                    name,
                    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
                )
                .map_err(|error| format!("写入 EPUB 成员 {name} 失败: {error}"))?;
            match storage {
                MemberStorage::Memory(data) => archive
                    .write_all(data)
                    .map_err(|error| format!("写入 EPUB 成员 {name} 内容失败: {error}"))?,
                MemberStorage::Spool { offset, size } => self
                    .copy_spool_to(*offset, *size, &mut archive)
                    .map_err(|error| format!("写入 EPUB 成员 {name} 内容失败: {error}"))?,
                MemberStorage::Zip { index, size } => self
                    .copy_zip_to(*index, *size, &mut archive)
                    .map_err(|error| format!("写入 EPUB 成员 {name} 内容失败: {error}"))?,
            }
        }
        archive
            .finish()
            .map_err(|error| format!("完成 EPUB 写入失败: {error}"))
    }

    pub(crate) fn member_size(&self, name: &str) -> Option<u64> {
        self.members.get(name).map(MemberStorage::size)
    }

    pub(crate) fn read_opf_xml(&self) -> Result<String, String> {
        self.with_member_bytes(&self.opf_path, |data| {
            decode_epub_text(data, TextKind::Xml, &self.opf_path)
        })
    }

    pub fn mark_generated_by_tool(&mut self) -> Result<(), String> {
        let updated = add_tool_metadata(&self.read_opf_xml()?)?;
        let opf_path = self.opf_path.clone();
        self.insert_member(opf_path, encode_epub_text(&updated, TextKind::Xml))
    }

    fn read_storage(&self, name: &str, storage: &MemberStorage) -> Result<Vec<u8>, String> {
        match storage {
            MemberStorage::Memory(data) => Ok(data.clone()),
            MemberStorage::Spool { offset, size } => {
                let mut spool = self.spool_file.borrow_mut();
                let file = spool
                    .as_mut()
                    .ok_or_else(|| format!("EPUB 工作区临时文件缺失: {name}"))?;
                file.seek(SeekFrom::Start(*offset))
                    .map_err(|error| format!("定位工作区成员 {name} 失败: {error}"))?;
                let mut data = vec![0_u8; *size as usize];
                file.read_exact(&mut data)
                    .map_err(|error| format!("读取工作区成员 {name} 失败: {error}"))?;
                Ok(data)
            }
            MemberStorage::Zip { index, size } => self.with_input_archive(|archive| {
                let mut entry = archive
                    .by_index(*index)
                    .map_err(|error| format!("读取 EPUB 成员 {name} 失败: {error}"))?;
                let mut data = Vec::with_capacity(*size as usize);
                entry
                    .read_to_end(&mut data)
                    .map_err(|error| format!("读取 EPUB 成员 {name} 失败: {error}"))?;
                Ok(data)
            }),
        }
    }

    fn with_input_archive<T>(
        &self,
        read: impl FnOnce(&mut ZipArchive<File>) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut slot = self.input_archive.borrow_mut();
        if slot.is_none() {
            let path = self
                .input_path
                .as_ref()
                .ok_or_else(|| "EPUB 工作区没有输入 ZIP".to_string())?;
            let file = File::open(path)
                .map_err(|error| format!("无法重新打开 EPUB {}: {error}", path.display()))?;
            *slot = Some(ZipArchive::new(file).map_err(|error| format!("无效 EPUB ZIP: {error}"))?);
        }
        read(slot.as_mut().expect("input archive initialized"))
    }

    fn copy_spool_to(&self, offset: u64, size: u64, output: &mut impl Write) -> Result<(), String> {
        let mut spool = self.spool_file.borrow_mut();
        let file = spool
            .as_mut()
            .ok_or_else(|| "EPUB 工作区临时文件缺失".to_string())?;
        file.seek(SeekFrom::Start(offset))
            .map_err(|error| format!("定位工作区成员失败: {error}"))?;
        copy_exact(file, output, size)
    }

    fn copy_zip_to(&self, index: usize, size: u64, output: &mut impl Write) -> Result<(), String> {
        self.with_input_archive(|archive| {
            let mut entry = archive
                .by_index(index)
                .map_err(|error| format!("读取 EPUB 成员失败: {error}"))?;
            copy_exact(&mut entry, output, size)?;
            // `zip` verifies the member CRC when its reader reaches EOF.
            // `copy_exact` stops at the declared length, so one more read is
            // needed to reach EOF; otherwise corrupted members would be
            // re-packed with a fresh checksum.
            let mut buffer = [0_u8; MEMBER_COPY_BUFFER];
            match entry.read(&mut buffer) {
                Ok(0) => Ok(()),
                Ok(_) => Err("EPUB 成员长度与 ZIP 目录不一致".to_string()),
                Err(error) => Err(format!("校验 EPUB 成员失败: {error}")),
            }
        })
    }

    // Typeset image keys identify a member of this archive, never a filesystem path.
    pub(crate) fn source_image(&self, name: &str) -> Result<(String, u32, u64), String> {
        let Some(MemberStorage::Zip { index, size }) = self.members.get(name) else {
            return Err(format!("原书图片不存在：{name}"));
        };
        self.with_input_archive(|zip| {
            let entry = zip.by_index_raw(*index).map_err(|e| e.to_string())?;
            let crc = entry.crc32();
            Ok((image_key(*index, crc), crc, *size))
        })
    }

    pub(crate) fn source_image_member(&self, key: &str) -> Result<String, String> {
        let changed = || format!("原书图片已变更或不存在：{key}，请核对源 EPUB");
        let index = key
            .split_once('-')
            .and_then(|(i, _)| i.parse::<usize>().ok())
            .ok_or_else(changed)?;
        self.with_input_archive(|zip| {
            let entry = zip.by_index_raw(index).map_err(|_| changed())?;
            if entry.is_dir() || key != image_key(index, entry.crc32()) {
                return Err(changed());
            }
            decode_zip_member_name(entry.name_raw(), entry.name())
        })
    }

    pub(crate) fn stage_source_image(&self, source: &Self, name: &str) -> Result<PathBuf, String> {
        let Some(MemberStorage::Zip { index, size }) = source.members.get(name) else {
            return Err(format!("原书图片不存在：{name}"));
        };
        fs::create_dir_all(&self.workspace_dir).map_err(|e| e.to_string())?;
        let path = self.workspace_dir.join(format!("source-{index}"));
        let mut file = File::create_new(&path).map_err(|e| e.to_string())?;
        source.copy_zip_to(*index, *size, &mut file)?;
        Ok(path)
    }

    pub(crate) fn stage_asset(
        &mut self,
        name: String,
        input: &mut impl Read,
        size: u64,
    ) -> Result<(), String> {
        let storage = self.append_spool(size, |out| copy_exact(input, out, size))?;
        self.members.insert(name, storage);
        Ok(())
    }

    pub(crate) fn copy_asset_from(&mut self, source: &Self, name: &str) -> Result<(), String> {
        let storage = match source
            .members
            .get(name)
            .ok_or_else(|| format!("缺少资源 {name}"))?
        {
            MemberStorage::Spool { offset, size } => {
                self.append_spool(*size, |out| source.copy_spool_to(*offset, *size, out))?
            }
            MemberStorage::Zip { index, size } => {
                self.append_spool(*size, |out| source.copy_zip_to(*index, *size, out))?
            }
            MemberStorage::Memory(data) => self.spill_member(data)?,
        };
        self.members.insert(name.to_owned(), storage);
        Ok(())
    }

    fn spill_member(&self, data: &[u8]) -> Result<MemberStorage, String> {
        self.append_spool(data.len() as u64, |file| {
            file.write_all(data)
                .map_err(|error| format!("写入工作区临时文件失败: {error}"))
        })
    }

    fn append_spool(
        &self,
        size: u64,
        write: impl FnOnce(&mut File) -> Result<(), String>,
    ) -> Result<MemberStorage, String> {
        self.ensure_spool()?;
        let mut spool = self.spool_file.borrow_mut();
        let file = spool
            .as_mut()
            .ok_or_else(|| "EPUB 工作区临时文件缺失".to_string())?;
        let offset = file
            .seek(SeekFrom::End(0))
            .map_err(|error| format!("定位工作区临时文件失败: {error}"))?;
        write(file)?;
        Ok(MemberStorage::Spool { offset, size })
    }

    fn ensure_spool(&self) -> Result<(), String> {
        if self.spool_file.borrow().is_some() {
            return Ok(());
        }
        fs::create_dir_all(&self.workspace_dir).map_err(|error| {
            format!(
                "创建工作区临时目录 {} 失败: {error}",
                self.workspace_dir.display()
            )
        })?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(self.workspace_dir.join("members.bin"))
            .map_err(|error| format!("创建工作区临时文件失败: {error}"))?;
        *self.spool_file.borrow_mut() = Some(file);
        Ok(())
    }
}

fn is_in_memory_member(name: &str, size: u64) -> bool {
    if size > MAX_RESIDENT_MEMBER {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    [
        ".xhtml", ".html", ".htm", ".css", ".svg", ".opf", ".ncx", ".xml",
    ]
    .iter()
    .any(|extension| lower.ends_with(extension))
}

fn workspace_directory(base: Option<&Path>) -> PathBuf {
    let base = base.map_or_else(std::env::temp_dir, Path::to_path_buf);
    let id = NEXT_WORKSPACE_ID.fetch_add(1, Ordering::Relaxed);
    base.join(format!(".epub-tool-workspace-{}-{id}", std::process::id()))
}

fn copy_exact(
    input: &mut impl Read,
    output: &mut impl Write,
    mut remaining: u64,
) -> Result<(), String> {
    let mut buffer = vec![0_u8; MEMBER_COPY_BUFFER];
    while remaining > 0 {
        let limit = remaining.min(buffer.len() as u64) as usize;
        let read = input
            .read(&mut buffer[..limit])
            .map_err(|error| format!("读取 EPUB 成员失败: {error}"))?;
        if read == 0 {
            return Err("EPUB 成员长度与 ZIP 目录不一致".to_string());
        }
        output
            .write_all(&buffer[..read])
            .map_err(|error| format!("写入 EPUB 成员失败: {error}"))?;
        remaining -= read as u64;
    }
    Ok(())
}

/// Decode a ZIP member path.
///
/// OCF requires UTF-8 file names, but many EPUB producers omit ZIP language
/// encoding flag bit 11. The `zip` crate then interprets the raw bytes as
/// CP437, so CJK names no longer match percent-decoded OPF hrefs.
fn decode_zip_member_name(raw_name: &[u8], fallback_name: &str) -> Result<String, String> {
    let name = std::str::from_utf8(raw_name).unwrap_or(fallback_name);
    normalize_member_path(name)
}

pub fn normalize_member_path(value: &str) -> Result<String, String> {
    let path = value.replace('\\', "/");
    if path.is_empty() || path.starts_with('/') {
        return Err(format!("EPUB 包含不安全路径: {value}"));
    }
    let mut normalized = Vec::new();
    for part in path.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if normalized.pop().is_none() {
                return Err(format!("EPUB 包含不安全路径: {value}"));
            }
            continue;
        }
        normalized.push(part);
    }
    if normalized.is_empty() {
        return Err(format!("EPUB 包含不安全路径: {value}"));
    }
    Ok(normalized.join("/"))
}

pub fn resolve_reference(document_path: &str, reference: &str) -> Result<Option<String>, String> {
    let (path, _) = split_reference_suffix(reference);
    if path.is_empty() || is_external_reference(path) {
        return Ok(None);
    }
    let decoded = percent_decode_str(path)
        .decode_utf8()
        .map_err(|_| format!("EPUB 引用不是有效 UTF-8: {reference}"))?;
    let base = document_path
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory);
    let combined = if base.is_empty() {
        decoded.into_owned()
    } else {
        format!("{base}/{decoded}")
    };
    normalize_member_path(&combined).map(Some)
}

pub fn rewrite_reference(reference: &str, document_path: &str, target_path: &str) -> String {
    let (_, suffix) = split_reference_suffix(reference);
    let base = document_path
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory);
    let relative = relative_member_path(base, target_path);
    format!(
        "{}{}",
        utf8_percent_encode(&relative, URL_PATH_ENCODE_SET),
        suffix
    )
}

pub fn media_type_for(path: &str) -> &'static str {
    match path
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
    {
        Some(extension) if extension == "jpg" || extension == "jpeg" => "image/jpeg",
        Some(extension) if extension == "png" => "image/png",
        Some(extension) if extension == "webp" => "image/webp",
        Some(extension) if extension == "bmp" => "image/bmp",
        Some(extension) if extension == "gif" => "image/gif",
        Some(extension) if extension == "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn find_opf_path(
    container: &[u8],
    contains_member: impl Fn(&str) -> bool,
) -> Result<String, String> {
    let container = decode_epub_text(container, TextKind::Xml, "META-INF/container.xml")?;
    let marker = "full-path";
    let value_start = container
        .find(marker)
        .and_then(|index| {
            container[index + marker.len()..]
                .find('=')
                .map(|offset| index + marker.len() + offset + 1)
        })
        .ok_or_else(|| "container.xml 缺少 OPF rootfile".to_string())?;
    let after_equals = container[value_start..].trim_start();
    let quote = after_equals
        .chars()
        .next()
        .filter(|value| *value == '\'' || *value == '"')
        .ok_or_else(|| "container.xml 的 OPF 路径无效".to_string())?;
    let rest = &after_equals[quote.len_utf8()..];
    let end = rest
        .find(quote)
        .ok_or_else(|| "container.xml 的 OPF 路径无效".to_string())?;
    let opf_path = normalize_member_path(&rest[..end])?;
    if !contains_member(&opf_path) {
        return Err(format!("EPUB 缺少 OPF 文件: {opf_path}"));
    }
    Ok(opf_path)
}

fn add_tool_metadata(opf: &str) -> Result<String, String> {
    if opf.contains("name=\"generator\" content=\"Epub Tool\"")
        || opf.contains("name='generator' content='Epub Tool'")
    {
        return Ok(opf.to_string());
    }
    let meta = "<meta name=\"generator\" content=\"Epub Tool\" />";
    if let Some(index) = opf.find("</metadata>") {
        let prefix = opf[..index].trim_end();
        let closing_indent = opf[..index]
            .rsplit_once('\n')
            .map(|(_, line)| line)
            .filter(|line| {
                line.chars()
                    .all(|character| matches!(character, ' ' | '\t'))
            })
            .unwrap_or("");
        return Ok(format!(
            "{prefix}\n{closing_indent}  {meta}\n{closing_indent}{}",
            &opf[index..]
        ));
    }
    if let Some(index) = opf.find("</package>") {
        return Ok(format!(
            "{}  <metadata>\n    {meta}\n  </metadata>\n{}",
            &opf[..index],
            &opf[index..]
        ));
    }
    Err("content.opf 缺少 package 节点，无法写入工具元数据".to_string())
}

fn split_reference_suffix(reference: &str) -> (&str, &str) {
    let suffix_index = reference
        .char_indices()
        .find_map(|(index, character)| matches!(character, '?' | '#').then_some(index));
    suffix_index.map_or((reference, ""), |index| reference.split_at(index))
}

fn is_external_reference(path: &str) -> bool {
    path.starts_with('/')
        || path.starts_with("//")
        || path.contains("://")
        || path.starts_with("data:")
}

pub(crate) fn relative_member_path(from_directory: &str, target_path: &str) -> String {
    let from: Vec<&str> = from_directory
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let target: Vec<&str> = target_path
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let common = from
        .iter()
        .zip(&target)
        .take_while(|(left, right)| left == right)
        .count();
    let mut result = vec![".."; from.len().saturating_sub(common)];
    result.extend_from_slice(&target[common..]);
    if result.is_empty() {
        ".".to_string()
    } else {
        result.join("/")
    }
}

fn create_temporary_output(parent: &Path) -> Result<(PathBuf, File), String> {
    loop {
        let id = NEXT_OUTPUT_ID.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".epub-tool-output-{}-{id}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!("创建临时 EPUB 失败 {}: {error}", path.display()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        add_tool_metadata, decode_zip_member_name, normalize_member_path, relative_member_path,
        resolve_reference, EpubWorkspace, MemberStorage, MAX_RESIDENT_MEMBER,
    };
    use std::{
        fs,
        io::{Cursor, Read, Write},
        path::Path,
        time::{SystemTime, UNIX_EPOCH},
    };
    use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

    fn test_epub_bytes(entries: &[(&str, &[u8])], stored: &[(&str, &[u8])]) -> Vec<u8> {
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        write_test_entry(
            &mut archive,
            "mimetype",
            b"application/epub+zip",
            CompressionMethod::Stored,
        );
        for (name, content) in entries {
            write_test_entry(&mut archive, name, content, CompressionMethod::Deflated);
        }
        for (name, content) in stored {
            write_test_entry(&mut archive, name, content, CompressionMethod::Stored);
        }
        archive.finish().unwrap().into_inner()
    }

    fn write_test_epub(path: &Path, entries: &[(&str, &[u8])], stored: &[(&str, &[u8])]) {
        fs::write(path, test_epub_bytes(entries, stored)).unwrap();
    }

    fn write_test_entry(
        archive: &mut ZipWriter<Cursor<Vec<u8>>>,
        name: &str,
        content: &[u8],
        compression: CompressionMethod,
    ) {
        archive
            .start_file::<_, ()>(
                name,
                SimpleFileOptions::default().compression_method(compression),
            )
            .unwrap();
        archive.write_all(content).unwrap();
    }

    #[test]
    fn member_paths_reject_parent_traversal() {
        assert!(normalize_member_path("../escape").is_err());
        assert!(normalize_member_path("/escape").is_err());
        assert_eq!(
            normalize_member_path("OPS/./chapter.xhtml").unwrap(),
            "OPS/chapter.xhtml"
        );
    }

    #[test]
    fn resolves_and_rewrites_book_relative_paths() {
        assert_eq!(
            resolve_reference("OPS/Text/chapter.xhtml", "../Images/a.webp").unwrap(),
            Some("OPS/Images/a.webp".to_string())
        );
        assert_eq!(
            relative_member_path("OPS/Text", "OPS/Images/a.png"),
            "../Images/a.png"
        );
    }

    #[test]
    fn writes_generator_metadata_without_disturbing_surrounding_whitespace() {
        let opf = "<metadata>\n    <meta name=\"cover\" content=\"cover.jpg\"/>\n  </metadata>";
        assert_eq!(
            add_tool_metadata(opf).unwrap(),
            "<metadata>\n    <meta name=\"cover\" content=\"cover.jpg\"/>\n    <meta name=\"generator\" content=\"Epub Tool\" />\n  </metadata>"
        );
    }

    #[test]
    fn keeps_structured_text_in_memory_and_streams_assets() {
        let path = std::env::temp_dir().join(format!(
            "epub-tool-stream-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        let epub_path = path.join("book.epub");
        let image = (0..2 * 1024 * 1024)
            .map(|index: usize| (index.wrapping_mul(2654435761) % 251) as u8)
            .collect::<Vec<_>>();
        let font = (0..1024 * 1024)
            .map(|index: usize| (index.wrapping_mul(40503) % 253) as u8)
            .collect::<Vec<_>>();
        write_test_epub(
            &epub_path,
            &[
                (
                    "META-INF/container.xml",
                    br#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#.as_slice(),
                ),
                (
                    "OEBPS/content.opf",
                    br#"<package><manifest><item id="chapter" href="Text/chapter.xhtml" media-type="application/xhtml+xml"/><item id="css" href="Styles/book.css" media-type="text/css"/><item id="image" href="Images/large.bin" media-type="image/png"/><item id="font" href="Fonts/book.ttf" media-type="font/ttf"/></manifest></package>"#.as_slice(),
                ),
                (
                    "OEBPS/Text/chapter.xhtml",
                    br#"<html><body><img src="../Images/large.bin"/></body></html>"#.as_slice(),
                ),
                (
                    "OEBPS/Styles/book.css",
                    b"body { color: #000; }".as_slice(),
                ),
                ("OEBPS/Images/large.bin", image.as_slice()),
                ("OEBPS/Fonts/book.ttf", font.as_slice()),
            ],
            &[],
        );

        let mut workspace = EpubWorkspace::load(&epub_path, Some(&path), |_| {}).unwrap();
        assert!(matches!(
            workspace.members.get("OEBPS/Text/chapter.xhtml"),
            Some(MemberStorage::Memory(_))
        ));
        assert!(matches!(
            workspace.members.get("OEBPS/Styles/book.css"),
            Some(MemberStorage::Memory(_))
        ));
        assert!(matches!(
            workspace.members.get("OEBPS/content.opf"),
            Some(MemberStorage::Memory(_))
        ));
        for lazy in ["OEBPS/Images/large.bin", "OEBPS/Fonts/book.ttf"] {
            assert!(
                matches!(workspace.members.get(lazy), Some(MemberStorage::Zip { .. })),
                "{lazy} should stay compressed until read"
            );
        }
        assert_eq!(
            workspace.read_member("OEBPS/Images/large.bin").unwrap(),
            image
        );
        assert_eq!(workspace.read_member("OEBPS/Fonts/book.ttf").unwrap(), font);
        assert!(workspace.members_size() >= image.len() as u64 + font.len() as u64);

        let replacement = vec![0x7e_u8; 3 * 1024 * 1024];
        workspace
            .insert_member("OEBPS/Images/extra.bin".to_string(), replacement.clone())
            .unwrap();
        assert!(matches!(
            workspace.members.get("OEBPS/Images/extra.bin"),
            Some(MemberStorage::Spool { .. })
        ));
        assert_eq!(
            workspace.read_member("OEBPS/Images/extra.bin").unwrap(),
            replacement
        );

        let output = path.join("out.epub");
        workspace.write(&output).unwrap();
        let mut archive = ZipArchive::new(fs::File::open(&output).unwrap()).unwrap();
        let mut restored_image = Vec::new();
        archive
            .by_name("OEBPS/Images/large.bin")
            .unwrap()
            .read_to_end(&mut restored_image)
            .unwrap();
        assert_eq!(restored_image, image);
        let mut restored_extra = Vec::new();
        archive
            .by_name("OEBPS/Images/extra.bin")
            .unwrap()
            .read_to_end(&mut restored_extra)
            .unwrap();
        assert_eq!(restored_extra, replacement);
        drop(archive);
        drop(workspace);
        assert!(
            fs::read_dir(&path).unwrap().all(|entry| !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".epub-tool-workspace-")),
            "workspace spool directory should be removed on drop"
        );
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn keeps_small_structured_text_resident_and_large_text_lazy() {
        let path = std::env::temp_dir().join(format!(
            "epub-tool-resident-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        let epub_path = path.join("book.epub");
        let big_xhtml = (0..MAX_RESIDENT_MEMBER as usize + 1)
            .map(|index: usize| (index.wrapping_mul(2654435761) % 251) as u8)
            .collect::<Vec<_>>();
        write_test_epub(
            &epub_path,
            &[
                (
                    "META-INF/container.xml",
                    br#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#.as_slice(),
                ),
                (
                    "OEBPS/content.opf",
                    br#"<package><manifest><item id="ch" href="text/ch1.xhtml" media-type="application/xhtml+xml"/><item id="css" href="style.css" media-type="text/css"/><item id="svg" href="pic.svg" media-type="image/svg+xml"/></manifest></package>"#.as_slice(),
                ),
                (
                    "OEBPS/toc.ncx",
                    br#"<ncx><navMap/></ncx>"#.as_slice(),
                ),
                ("OEBPS/style.css", b"body { color: #000; }".as_slice()),
                (
                    "OEBPS/text/ch1.xhtml",
                    br#"<html><body><p>text</p></body></html>"#.as_slice(),
                ),
                (
                    "OEBPS/pic.svg",
                    br#"<svg xmlns="http://www.w3.org/2000/svg"><rect/></svg>"#.as_slice(),
                ),
                ("OEBPS/img/cover.jpg", b"jpg".as_slice()),
                ("OEBPS/fonts/a.ttf", b"font".as_slice()),
                ("OEBPS/text/big.xhtml", big_xhtml.as_slice()),
            ],
            &[],
        );

        let workspace = EpubWorkspace::load(&epub_path, Some(&path), |_| {}).unwrap();
        {
            let lazy = EpubWorkspace::open_for_typesetting(&epub_path).unwrap();
            assert_eq!(lazy.opf_path, workspace.opf_path);
            for name in [
                "OEBPS/text/ch1.xhtml",
                "OEBPS/text/big.xhtml",
                "OEBPS/style.css",
                "OEBPS/fonts/a.ttf",
                "OEBPS/img/cover.jpg",
            ] {
                assert!(matches!(
                    lazy.members.get(name),
                    Some(MemberStorage::Zip { .. })
                ));
            }
            let page = "OEBPS/text/ch1.xhtml";
            assert_eq!(
                lazy.read_member(page).unwrap(),
                workspace.read_member(page).unwrap()
            );
            assert!(matches!(
                lazy.members.get(page),
                Some(MemberStorage::Zip { .. })
            ));
        }
        for resident in [
            "OEBPS/content.opf",
            "OEBPS/toc.ncx",
            "OEBPS/style.css",
            "OEBPS/text/ch1.xhtml",
            "OEBPS/pic.svg",
            "META-INF/container.xml",
        ] {
            assert!(
                matches!(
                    workspace.members.get(resident),
                    Some(MemberStorage::Memory(_))
                ),
                "{resident} should be resident"
            );
        }
        for lazy in [
            "OEBPS/img/cover.jpg",
            "OEBPS/fonts/a.ttf",
            "OEBPS/text/big.xhtml",
        ] {
            assert!(
                matches!(workspace.members.get(lazy), Some(MemberStorage::Zip { .. })),
                "{lazy} should stay lazy"
            );
        }
        drop(workspace);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn write_propagates_crc_errors_for_lazy_zip_members() {
        let path = std::env::temp_dir().join(format!(
            "epub-tool-crc-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        let epub_path = path.join("book.epub");
        let image = (0..4096)
            .map(|index: usize| (index.wrapping_mul(2654435761) % 251) as u8)
            .collect::<Vec<_>>();
        let mut data = test_epub_bytes(
            &[
                (
                    "META-INF/container.xml",
                    br#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#.as_slice(),
                ),
                ("OEBPS/content.opf", b"<package/>".as_slice()),
                (
                    "OEBPS/Text/chapter.xhtml",
                    b"<html><body><p>text</p></body></html>".as_slice(),
                ),
            ],
            &[("OEBPS/Images/cover.bin", image.as_slice())],
        );
        corrupt_stored_member(&mut data, "OEBPS/Images/cover.bin");
        fs::write(&epub_path, data).unwrap();

        let workspace = EpubWorkspace::load(&epub_path, Some(&path), |_| {}).unwrap();
        assert!(matches!(
            workspace.members.get("OEBPS/Images/cover.bin"),
            Some(MemberStorage::Zip { .. })
        ));
        let output = path.join("out.epub");
        let error = workspace
            .write(&output)
            .expect_err("a corrupted lazy member must not be re-packed with a new checksum");
        assert!(
            error.contains("校验") || error.to_ascii_lowercase().contains("checksum"),
            "unexpected error: {error}"
        );
        assert!(
            !output.exists(),
            "failed write must not leave an output file"
        );
        let previous = test_epub_bytes(&[("old.xhtml", b"previous output")], &[]);
        fs::write(&output, &previous).unwrap();
        let error = workspace
            .write(&output)
            .expect_err("the new archive must still fail when an output exists");
        assert!(
            error.contains("校验") || error.to_ascii_lowercase().contains("checksum"),
            "unexpected error: {error}"
        );
        assert_eq!(fs::read(&output).unwrap(), previous);
        drop(workspace);
        assert_eq!(fs::read_dir(&path).unwrap().count(), 2);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn write_replaces_an_existing_output_with_the_finished_archive() {
        let path = std::env::temp_dir().join(format!(
            "epub-tool-overwrite-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        let output = path.join("out.epub");
        write_test_epub(&output, &[("old.xhtml", b"previous output")], &[]);

        let mut workspace = EpubWorkspace::empty(Some(&path));
        workspace
            .insert_member("new.xhtml".into(), b"new output".to_vec())
            .unwrap();
        workspace.write(&output).unwrap();

        let mut archive = ZipArchive::new(fs::File::open(&output).unwrap()).unwrap();
        let mut contents = String::new();
        archive
            .by_name("new.xhtml")
            .unwrap()
            .read_to_string(&mut contents)
            .unwrap();
        assert_eq!(contents, "new output");
        assert!(archive.by_name("old.xhtml").is_err());
        assert_eq!(archive.by_index(0).unwrap().name(), "mimetype");
        drop(archive);
        drop(workspace);
        assert_eq!(fs::read_dir(&path).unwrap().count(), 1);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn prefers_utf8_zip_names_when_the_language_encoding_flag_is_missing() {
        assert_eq!(
            decode_zip_member_name("OEBPS/Fonts/华文隶书.ttf".as_bytes(), "mojibake").unwrap(),
            "OEBPS/Fonts/华文隶书.ttf"
        );
        assert_eq!(decode_zip_member_name(&[0x87], "ç").unwrap(), "ç");
        assert_eq!(
            resolve_reference(
                "OEBPS/content.opf",
                "Fonts/%E5%8D%8E%E6%96%87%E9%9A%B6%E4%B9%A6.ttf"
            )
            .unwrap(),
            Some("OEBPS/Fonts/华文隶书.ttf".to_string())
        );

        let path = std::env::temp_dir().join(format!(
            "epub-tool-zip-utf8-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        let epub_path = path.join("book.epub");
        write_unflagged_cjk_font_epub(&epub_path);

        let mut archive = ZipArchive::new(fs::File::open(&epub_path).unwrap()).unwrap();
        let mut font_name = None;
        let mut font_name_raw = None;
        for index in 0..archive.len() {
            let entry = archive.by_index(index).unwrap();
            if entry.name_raw().ends_with("华文隶书.ttf".as_bytes()) {
                font_name = Some(entry.name().to_string());
                font_name_raw = Some(entry.name_raw().to_vec());
                break;
            }
        }
        assert_ne!(font_name.as_deref(), Some("OEBPS/Fonts/华文隶书.ttf"));
        assert_eq!(
            font_name_raw.as_deref(),
            Some("OEBPS/Fonts/华文隶书.ttf".as_bytes())
        );

        let workspace = EpubWorkspace::load(&epub_path, None, |_| {}).unwrap();
        assert!(workspace.contains_member("OEBPS/Fonts/华文隶书.ttf"));
        fs::remove_dir_all(path).unwrap();
    }

    fn write_unflagged_cjk_font_epub(path: &Path) {
        let mut data = test_epub_bytes(
            &[],
            &[
                (
                    "META-INF/container.xml",
                    r#"<?xml version="1.0"?><container><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.as_bytes(),
                ),
                (
                    "OEBPS/content.opf",
                    r#"<?xml version="1.0" encoding="UTF-8"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata/><manifest><item id="font" href="Fonts/%E5%8D%8E%E6%96%87%E9%9A%B6%E4%B9%A6.ttf" media-type="application/x-font-ttf"/></manifest><spine/></package>"#.as_bytes(),
                ),
                ("OEBPS/Fonts/华文隶书.ttf", b"font-bytes"),
            ],
        );
        clear_zip_language_encoding_flag(&mut data, "OEBPS/Fonts/华文隶书.ttf");
        fs::write(path, data).unwrap();
    }

    fn clear_zip_language_encoding_flag(data: &mut [u8], file_name: &str) {
        let file_name = file_name.as_bytes();
        patch_zip_flag(data, b"PK\x03\x04", 30, 6, file_name);
        patch_zip_flag(data, b"PK\x01\x02", 46, 8, file_name);
    }

    fn corrupt_stored_member(data: &mut [u8], target: &str) {
        let mut cursor = 0;
        while cursor + 30 <= data.len() && data[cursor..].starts_with(b"PK\x03\x04") {
            let name_len = u16::from_le_bytes([data[cursor + 26], data[cursor + 27]]) as usize;
            let extra_len = u16::from_le_bytes([data[cursor + 28], data[cursor + 29]]) as usize;
            let compressed_size = u32::from_le_bytes([
                data[cursor + 18],
                data[cursor + 19],
                data[cursor + 20],
                data[cursor + 21],
            ]) as usize;
            let name_start = cursor + 30;
            let name_end = name_start + name_len;
            let data_start = name_end + extra_len;
            if &data[name_start..name_end] == target.as_bytes() {
                data[data_start] ^= 0xff;
                return;
            }
            cursor = data_start + compressed_size;
        }
        panic!("stored member not found: {target}");
    }

    fn patch_zip_flag(
        data: &mut [u8],
        signature: &[u8],
        file_name_offset: usize,
        flags_offset: usize,
        file_name: &[u8],
    ) {
        let mut search = 0;
        while search + signature.len() <= data.len() {
            if data[search..].starts_with(signature) {
                let name_at = search + file_name_offset;
                if data.get(name_at..name_at + file_name.len()) == Some(file_name) {
                    let flags_at = search + flags_offset;
                    let flags = u16::from_le_bytes([data[flags_at], data[flags_at + 1]]);
                    data[flags_at..flags_at + 2]
                        .copy_from_slice(&(flags & !(1 << 11)).to_le_bytes());
                }
            }
            search += 1;
        }
    }
}
