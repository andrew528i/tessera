use arbitrary::{Result as ArbitraryResult, Unstructured};
use tessera_core::import::{self, Format, Parsed};

pub fn known(id: &str) -> bool {
    std::env::var("TESSERA_FUZZ_KNOWN")
        .map(|list| list.split(',').any(|item| item.trim() == id))
        .unwrap_or(false)
}

pub fn csv_cell(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

pub fn csv_line(cells: &[&str]) -> String {
    cells.iter().map(|cell| csv_cell(cell)).collect::<Vec<_>>().join(",")
}

pub fn check_import(format: Format, parsed: &Parsed, expected: Option<usize>) {
    assert_eq!(parsed.format, format, "the parser reported another format");
    assert!(parsed.drafts.len() <= import::MAX_ENTRIES, "more drafts than the import limit: {}", parsed.drafts.len());
    assert!(parsed.drafts.len() + parsed.skipped.len() <= import::MAX_ENTRIES, "drafts and skipped exceed the import limit");
    if let Some(expected) = expected {
        assert_eq!(parsed.drafts.len(), expected, "the imported entry count is not the count the file holds");
    }
    for draft in &parsed.drafts {
        assert!(!draft.key.is_empty(), "a draft has an empty key");
        assert!(draft.changes.iter().any(|change| change.name == tessera_core::item::field::TITLE), "a draft has no title");
    }
}

pub fn text<'a>(u: &mut Unstructured<'a>) -> ArbitraryResult<String> {
    if u.is_empty() {
        return Ok(String::new());
    }
    let len = u.int_in_range(0..=24)?;
    let bytes = u.bytes(len)?;
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

pub fn pick<'a>(u: &mut Unstructured<'a>, options: &[&'a str]) -> ArbitraryResult<String> {
    if options.is_empty() {
        return Ok(String::new());
    }
    Ok(u.choose(options)?.to_string())
}

pub fn rows<'a>(u: &mut Unstructured<'a>, columns: usize, max_rows: usize) -> ArbitraryResult<Vec<Vec<String>>> {
    let count = u.int_in_range(0..=max_rows)?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let mut row = Vec::with_capacity(columns);
        for _ in 0..columns {
            row.push(text(u)?);
        }
        out.push(row);
    }
    Ok(out)
}

pub fn xml_escape(text: &str) -> String {
    let clean: String = text
        .chars()
        .map(|character| if character.is_control() && !matches!(character, '\t' | '\n' | '\r') { ' ' } else { character })
        .collect();
    clean.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

pub fn stored_zip(name: &str, data: &[u8]) -> Vec<u8> {
    let crc = crc32(data);
    let name = name.as_bytes();
    let mut out = Vec::with_capacity(30 + name.len() + data.len() + 46 + name.len() + 22);
    let offset = 0u32;
    out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&(name.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(name);
    out.extend_from_slice(data);
    let directory_offset = out.len() as u32;
    out.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&(name.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(name);
    let directory_size = out.len() as u32 - directory_offset;
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&directory_size.to_le_bytes());
    out.extend_from_slice(&directory_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}
