pub mod image;
pub mod impose;
pub mod pdf;

pub use image::{
    DocError, PreparedImageJob, PrintImageOptions, encode_ascii85, prepare_image_postscript,
};
pub use impose::{
    CellPlacement, FitMode, ImpositionGrid, Orientation, PaperSize, Placement, RegistrationTarget,
    SheetLayout, apply_back_registration, compute_placement, compute_sheet_layout,
    render_crop_marks_ps, should_rotate_90, should_rotate_90_for_grid,
};
pub use pdf::{
    PdfColorMode, PdfDirectOptions, PdfDuplex, PdfInfo, build_pdf_direct_job, inspect_pdf_bytes,
    inspect_pdf_file,
};

pub mod pdf_render;

pub use pdf::{PdfPreflightInfo, PdfRecommendedMode, parse_page_range};
pub use pdf_render::{
    PreparedPdfRipJob, RenderedPdfPage, is_pdfium_available, prepare_pdf_rip_postscript,
    render_pdf_page_rgb,
};

pub mod prepress;

pub use prepress::{PrepressAdjustments, apply_tonal_adjustments, expand_with_mirror_bleed};
pub mod booklet;

pub use booklet::{
    BookletBinding, BookletConfig, BookletSpread, BookletSpreadGeometry, compute_booklet_geometry,
    compute_booklet_spreads, prepare_pdf_booklet_postscript, render_booklet_spread_preview_rgb,
};
pub mod nup;

pub use nup::{
    NupPreviewSheet, compute_nup_sheets, prepare_pdf_nup_postscript,
    render_pdf_nup_sheet_preview_rgb,
};
pub mod vdp;

pub use vdp::{
    VdpCellEntry, VdpColor, VdpConfig, VdpFont, VdpOrder, VdpPerfLineMm, VdpSheet,
    VdpTextOverlayMm, build_vdp_preview_overlays, compute_vdp_sheets, emit_vdp_ps_pages,
    vdp_ps_prolog,
};
pub mod calibration;

pub use calibration::{CalibrationSheetOptions, build_duplex_calibration_postscript};
pub use pdf_render::set_pdfium_resource_dir;
