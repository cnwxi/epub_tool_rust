mod edit_metadata;
pub(crate) mod image_compress;
mod image_processing;
pub(crate) mod image_to_webp;
pub(crate) mod webp_to_img;

pub(crate) use edit_metadata::read_epub_cover;
pub(crate) use edit_metadata::EditMetadataTask;
pub(crate) use image_processing::{encode_image, ImageProcessOutcome, ImageTask};
