//! Shared EPUB storage, package documents and resource references.
pub(crate) mod cover;
pub(crate) mod metadata;
mod package;
mod paths;
mod references;
mod workspace;

pub(crate) use package::{escape, XHTML_PROLOG};
pub(crate) use paths::{extension_of, media_type_for, relative_member_path, resolve_reference};
pub(crate) use references::rewrite_references;
pub(crate) use workspace::{EpubWorkspace, MemberStorage};
