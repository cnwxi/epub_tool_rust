use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformCapabilities {
    pub platform: &'static str,
    pub runtime: &'static str,
    pub supports_directory_picker: bool,
    pub supports_directory_scan: bool,
    pub supports_open_path: bool,
    pub requires_output_export: bool,
    pub supports_file_associations: bool,
    pub supports_font_ocr: bool,
}

impl PlatformCapabilities {
    pub fn current() -> Self {
        if cfg!(target_os = "android") {
            Self::for_platform("android")
        } else {
            Self::for_platform(std::env::consts::OS)
        }
    }

    fn for_platform(platform: &'static str) -> Self {
        let desktop = matches!(platform, "macos" | "windows" | "linux");
        Self {
            platform,
            runtime: "inProcess",
            supports_directory_picker: desktop || platform == "android",
            supports_directory_scan: desktop,
            supports_open_path: desktop,
            requires_output_export: false,
            supports_file_associations: desktop,
            supports_font_ocr: desktop || platform == "android",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PlatformCapabilities;

    #[test]
    fn android_supports_output_directories_and_font_ocr_without_desktop_paths() {
        let capabilities = PlatformCapabilities::for_platform("android");
        assert_eq!(capabilities.platform, "android");
        assert_eq!(capabilities.runtime, "inProcess");
        assert!(!capabilities.requires_output_export);
        assert!(capabilities.supports_directory_picker);
        assert!(!capabilities.supports_directory_scan);
        assert!(!capabilities.supports_open_path);
        assert!(capabilities.supports_font_ocr);
    }

    #[test]
    fn desktop_platforms_preserve_path_and_font_capabilities() {
        for platform in ["macos", "windows", "linux"] {
            let capabilities = PlatformCapabilities::for_platform(platform);
            assert_eq!(capabilities.platform, platform);
            assert_eq!(capabilities.runtime, "inProcess");
            assert!(capabilities.supports_directory_picker);
            assert!(capabilities.supports_directory_scan);
            assert!(capabilities.supports_open_path);
            assert!(capabilities.supports_file_associations);
            assert!(!capabilities.requires_output_export);
            assert!(capabilities.supports_font_ocr);
        }
    }

    #[test]
    fn current_capabilities_report_the_compiled_target() {
        let capabilities = PlatformCapabilities::current();
        if cfg!(target_os = "android") {
            assert_eq!(capabilities.platform, "android");
            assert!(!capabilities.requires_output_export);
            assert!(!capabilities.supports_open_path);
            assert!(capabilities.supports_font_ocr);
        } else {
            assert_eq!(capabilities.platform, std::env::consts::OS);
            assert!(!capabilities.requires_output_export);
        }
    }
}
