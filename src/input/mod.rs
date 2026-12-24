pub mod barcode;
pub mod expiry_ocr;
pub mod label_match;
pub mod produce;

pub use barcode::{
    BarcodeFormat, DecodedBarcode, decode_barcode_from_image, decode_barcode_from_path,
    lookup_open_food_facts, validate_check_digit,
};
pub use expiry_ocr::parse_expiry_date;
pub use label_match::{IdentifySuggestion, build_identify_suggestions};
pub use produce::{PRODUCE_QUICK_PICKS, ProducePreset};
