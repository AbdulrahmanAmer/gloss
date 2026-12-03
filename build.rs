//! Puts assets/gloss.ico inside gloss.exe, so Explorer shows it for the program and for the files it opens.
//!
//! No crate and no resource compiler: this writes the compiled resource file (.res) by hand and gives it to
//! the linker, which accepts a .res next to the object files. Icon group 1 is the only group, so it is icon
//! index 0 of the exe, which is what tools/install.ps1 points the file type at.
//! To draw the icon again: tools/make-icon.ps1.

use std::env;
use std::fs;
use std::path::PathBuf;

const ICO: &str = "assets/gloss.ico";
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const GROUP_ID: u16 = 1;
const LANG_EN_US: u16 = 0x0409;
// MOVEABLE | DISCARDABLE for the images, and PURE as well for the group, as a resource compiler writes them.
const FLAGS_ICON: u16 = 0x1010;
const FLAGS_GROUP: u16 = 0x1030;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICO}");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        // Only the MSVC-style linkers (link.exe, lld-link) read a .res file.
        println!("cargo:warning=gloss.exe is built without its icon: this target's linker does not read .res files");
        return;
    }

    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico = fs::read(root.join(ICO)).unwrap_or_else(|e| panic!("cannot read {ICO}: {e}"));
    let res = res_from_ico(&ico).unwrap_or_else(|e| panic!("{ICO}: {e}"));
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("gloss-icon.res");
    fs::write(&out, res).unwrap_or_else(|e| panic!("cannot write {}: {e}", out.display()));
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Turns the bytes of an .ico file into the bytes of a .res file: one RT_ICON per image, numbered from 1,
/// and one RT_GROUP_ICON that lists them.
fn res_from_ico(ico: &[u8]) -> Result<Vec<u8>, String> {
    if u16_at(ico, 0) != Some(0) || u16_at(ico, 2) != Some(1) {
        return Err("not an icon file".into());
    }
    let count = u16_at(ico, 4).ok_or("cut short")? as usize;
    if count == 0 {
        return Err("holds no image".into());
    }

    let mut res = Vec::new();
    // Every .res file starts with one empty entry.
    push_resource(&mut res, 0, 0, 0, 0, &[]);

    // GRPICONDIR: reserved, type 1, count; then 14 bytes per image.
    let mut group = Vec::new();
    group.extend_from_slice(&0u16.to_le_bytes());
    group.extend_from_slice(&1u16.to_le_bytes());
    group.extend_from_slice(&(count as u16).to_le_bytes());

    for i in 0..count {
        // ICONDIRENTRY, 16 bytes: width, height, colours, reserved, planes, bits, size of image, offset of image.
        let at = 6 + 16 * i;
        let entry = ico.get(at..at + 16).ok_or("cut short in its list of images")?;
        let size = u32_at(entry, 8).ok_or("cut short")? as usize;
        let offset = u32_at(entry, 12).ok_or("cut short")? as usize;
        let image = offset
            .checked_add(size)
            .and_then(|end| ico.get(offset..end))
            .ok_or_else(|| format!("image {} lies outside the file", i + 1))?;
        let id = (i + 1) as u16;
        push_resource(&mut res, RT_ICON, id, FLAGS_ICON, LANG_EN_US, image);
        // GRPICONDIRENTRY: the same first 12 bytes, then the id of the RT_ICON in place of the file offset.
        group.extend_from_slice(&entry[..12]);
        group.extend_from_slice(&id.to_le_bytes());
    }
    push_resource(&mut res, RT_GROUP_ICON, GROUP_ID, FLAGS_GROUP, LANG_EN_US, &group);
    Ok(res)
}

/// One entry of a .res file. Type and name are numbers, so the header is always 32 bytes.
fn push_resource(res: &mut Vec<u8>, kind: u16, name: u16, flags: u16, language: u16, data: &[u8]) {
    res.extend_from_slice(&(data.len() as u32).to_le_bytes()); // DataSize
    res.extend_from_slice(&32u32.to_le_bytes()); // HeaderSize
    res.extend_from_slice(&0xFFFFu16.to_le_bytes()); // the type is a number
    res.extend_from_slice(&kind.to_le_bytes());
    res.extend_from_slice(&0xFFFFu16.to_le_bytes()); // the name is a number
    res.extend_from_slice(&name.to_le_bytes());
    res.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    res.extend_from_slice(&flags.to_le_bytes()); // MemoryFlags
    res.extend_from_slice(&language.to_le_bytes()); // LanguageId
    res.extend_from_slice(&0u32.to_le_bytes()); // Version
    res.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    res.extend_from_slice(data);
    while !res.len().is_multiple_of(4) {
        res.push(0);
    }
}
