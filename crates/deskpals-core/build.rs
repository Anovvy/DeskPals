use pbkdf2::pbkdf2_hmac;
use sha2::Sha256;
use std::collections::BTreeMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

const RELEASE_PBKDF2_ITERATIONS: u32 = 100_000;
const DEMO_PBKDF2_ITERATIONS: u32 = 1_000;

fn pet_variant_from_id(id: &str) -> Option<&'static str> {
    match id {
        "black_dog" => Some("PetId::BlackDog"),
        "black_cat" => Some("PetId::BlackCat"),
        "brazil_turtle" => Some("PetId::BrazilTurtle"),
        "nemo" => Some("PetId::Nemo"),
        "fat_cat" => Some("PetId::FatCat"),
        "kitten" => Some("PetId::Kitten"),
        "tepig" => Some("PetId::Tepig"),
        "oshawott" => Some("PetId::Oshawott"),
        _ => None,
    }
}

fn format_byte_array(bytes: &[u8]) -> String {
    let mut out = String::from("[");
    for (idx, b) in bytes.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "0x{b:02x}");
    }
    out.push(']');
    out
}

fn demo_entries() -> Vec<(String, &'static str)> {
    vec![
        ("demo_black_dog".to_string(), "PetId::BlackDog"),
        ("demo_black_cat".to_string(), "PetId::BlackCat"),
        ("demo_brazil_turtle".to_string(), "PetId::BrazilTurtle"),
        ("demo_nemo".to_string(), "PetId::Nemo"),
        ("demo_fat_cat".to_string(), "PetId::FatCat"),
        ("demo_kitten".to_string(), "PetId::Kitten"),
        ("demo_tepig".to_string(), "PetId::Tepig"),
        ("demo_oshawott".to_string(), "PetId::Oshawott"),
    ]
}

fn parse_secret_code_map(raw: &str) -> Vec<(String, &'static str)> {
    let parsed: BTreeMap<String, String> = serde_json::from_str(raw)
        .expect("DESKPALS_CODE_MAP must be a valid JSON object mapping codes to pet IDs");
    assert!(
        !parsed.is_empty(),
        "DESKPALS_CODE_MAP must contain at least one code mapping"
    );

    let mut entries = Vec::with_capacity(parsed.len());
    for (code, pet_id) in parsed {
        assert!(
            !code.is_empty(),
            "DESKPALS_CODE_MAP contains an empty personal code key"
        );
        let variant = pet_variant_from_id(&pet_id)
            .unwrap_or_else(|| panic!("Unknown pet_id '{pet_id}' in DESKPALS_CODE_MAP"));
        entries.push((code, variant));
    }
    entries
}

fn main() {
    println!("cargo:rerun-if-env-changed=DESKPALS_CODE_MAP");

    let raw_map = env::var("DESKPALS_CODE_MAP").unwrap_or_default();
    let trimmed = raw_map.trim();
    let (entries, iterations, using_demo) = if trimmed.is_empty() {
        (demo_entries(), DEMO_PBKDF2_ITERATIONS, true)
    } else {
        (
            parse_secret_code_map(trimmed),
            RELEASE_PBKDF2_ITERATIONS,
            false,
        )
    };

    let mut generated = String::new();
    let _ = writeln!(
        generated,
        "pub(crate) const CODE_HASH_ITERATIONS: u32 = {iterations};"
    );
    let _ = writeln!(
        generated,
        "pub(crate) const USING_DEMO_CODES: bool = {using_demo};"
    );
    let _ = writeln!(
        generated,
        "pub(crate) const CODE_HASH_ENTRIES: &[CodeHashEntry] = &["
    );

    for (code, pet_variant) in entries {
        let mut salt = [0u8; 16];
        getrandom::getrandom(&mut salt).expect("Failed to generate random salt for code entry");
        let mut hash = [0u8; 32];
        pbkdf2_hmac::<Sha256>(code.as_bytes(), &salt, iterations, &mut hash);

        let _ = writeln!(
            generated,
            "    CodeHashEntry {{ salt: {}, hash: {}, pet_id: {} }},",
            format_byte_array(&salt),
            format_byte_array(&hash),
            pet_variant
        );
    }

    let _ = writeln!(generated, "];");

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR not set by Cargo"));
    fs::write(out_dir.join("code_hashes.rs"), generated)
        .expect("Failed to write generated code_hashes.rs");
}
