pub mod icc;
pub mod preflight;
pub mod softproof;

pub use icc::{
    CmykImage, CmykPolicy, CmykStats, ColorError, ColorPipelineConfig, IccColorSpace,
    IccDeviceClass, IccProfileInfo, Intent, SourceSpace, convert_cmyk_to_cmyk,
    convert_image_file_to_cmyk, convert_rgb_to_cmyk, convert_rgb_to_cmyk_with_profile_bytes,
    convert_rgb_to_grayscale_cmyk,
    discover_system_profiles, inspect_icc_bytes, inspect_icc_file,
};
pub use preflight::{
    ImageColorMode, ImagePreflightReport, PreflightSeverity, extract_embedded_icc_from_image,
    inspect_image_preflight,
};
pub use softproof::{cmyk_to_srgb_preview, softproof_image_to_png};
