//! Symbols of the game's own executable, a Mach-O image, read where dyld mapped it.
//!
//! The macOS build is not stripped: its symbol table names every function and variable of the engine and of the game
//! ([`lookup`]).

use std::collections::HashMap;
use std::ffi::{c_char, CStr};

/// `MH_MAGIC_64`.
const MAGIC_64: u32 = 0xfeed_facf;
/// `MH_EXECUTE`: the file type of a program (not of a library).
const EXECUTABLE: u32 = 0x2;
/// `LC_SEGMENT_64`.
const LC_SEGMENT_64: u32 = 0x19;
/// `LC_SYMTAB`.
const LC_SYMTAB: u32 = 0x2;
/// `N_STAB`: the bits of a symbol's type that mark a debugger's entry.
const N_STAB: u8 = 0xe0;
/// `N_TYPE`: the bits of a symbol's type that tell where it is defined.
const N_TYPE: u8 = 0x0e;
/// `N_SECT`: defined in a section of this image.
const N_SECT: u8 = 0x0e;
/// `VM_PROT_READ | VM_PROT_WRITE | VM_PROT_COPY`: writable, the pages made the process's own first.
const WRITABLE_COPY: i32 = 0x1 | 0x2 | 0x10;

/// `struct mach_header_64`.
#[repr(C)]
struct Header {
    /// `MH_MAGIC_64`
    magic: u32,
    /// the processor and its kind
    cpu: [i32; 2],
    /// executable, library ...
    filetype: u32,
    /// how many load commands follow
    ncmds: u32,
    /// their size in bytes, flags, padding
    rest: [u32; 3],
}

/// The start of every load command.
#[repr(C)]
struct LoadCommand {
    /// which command
    cmd: u32,
    /// its size in bytes
    cmdsize: u32,
}

/// `struct segment_command_64`, as far as it is read.
#[repr(C)]
struct Segment {
    /// the command and its size
    command: LoadCommand,
    /// the segment's name
    segname: [u8; 16],
    /// where it is linked to
    vmaddr: u64,
    /// its size in memory
    vmsize: u64,
    /// where it is in the file
    fileoff: u64,
}

/// `struct symtab_command`.
#[repr(C)]
struct Symtab {
    /// the command and its size
    command: LoadCommand,
    /// the symbols' place in the file
    symoff: u32,
    /// how many symbols
    nsyms: u32,
    /// the strings' place in the file
    stroff: u32,
    /// the strings' size
    strsize: u32,
}

/// `struct nlist_64`.
#[repr(C)]
struct Nlist {
    /// the name's place among the strings
    strx: u32,
    /// its type
    kind: u8,
    /// the section it is defined in (from 1)
    sect: u8,
    /// more on it
    desc: u16,
    /// its address as linked
    value: u64,
}

extern "C" {
    /// How many images dyld has loaded.
    fn _dyld_image_count() -> u32;
    /// The header of the image dyld loaded as number `index`.
    fn _dyld_get_image_header(index: u32) -> *const Header;
    /// How far that image was moved from where it was linked to.
    fn _dyld_get_image_vmaddr_slide(index: u32) -> isize;
    /// This task's port.
    static mach_task_self_: u32;
    /// Changes how a range of this task's memory is protected.
    fn vm_protect(task: u32, address: usize, size: usize, set_maximum: i32, protection: i32) -> i32;
}

/// The main executable as dyld mapped it.
struct Image {
    /// how far it was moved from where it was linked to
    slide: usize,
    /// the symbols
    symbols: &'static [Nlist],
    /// the strings the symbols' names are in
    strings: &'static [u8],
}

impl Image {
    /// Reads the main executable's load commands. (It is not always the first image: an inserted library is listed before it.)
    ///
    /// # Safety
    /// Only reads what dyld mapped, which stays mapped for the life of the process.
    unsafe fn main() -> Option<Image> {
        let index = (0.._dyld_image_count()).find(|i| _dyld_get_image_header(*i).as_ref().is_some_and(|h| h.magic == MAGIC_64 && h.filetype == EXECUTABLE))?;
        let header = _dyld_get_image_header(index);
        let slide = _dyld_get_image_vmaddr_slide(index) as usize;
        let mut command = header.add(1) as *const LoadCommand;
        // (What the file holds past its segments' data is mapped with `__LINKEDIT`: file offset 0 would be at `linkedit`.)
        let (mut linkedit, mut symtab) = (None, None);
        for _ in 0..(*header).ncmds {
            match (*command).cmd {
                LC_SEGMENT_64 => {
                    let segment = &*(command as *const Segment);
                    if segment.segname.starts_with(b"__LINKEDIT\0") {
                        linkedit = Some(slide.wrapping_add(segment.vmaddr as usize).wrapping_sub(segment.fileoff as usize));
                    }
                }
                LC_SYMTAB => symtab = Some(&*(command as *const Symtab)),
                _ => {}
            }
            command = (command as *const u8).add((*command).cmdsize as usize) as *const LoadCommand;
        }
        let (base, table) = (linkedit?, symtab?);
        Some(Image {
            slide,
            symbols: std::slice::from_raw_parts((base + table.symoff as usize) as *const Nlist, table.nsyms as usize),
            strings: std::slice::from_raw_parts((base + table.stroff as usize) as *const u8, table.strsize as usize),
        })
    }

    /// The name of `symbol`, without the underscore every C name is given (None for a name that is not there).
    fn name(&self, symbol: &Nlist) -> Option<&'static [u8]> {
        let rest: &'static [u8] = self.strings.get(symbol.strx as usize..)?;
        // SAFETY: the string table ends in a NUL, and `rest` lies inside it.
        let name = unsafe { CStr::from_ptr(rest.as_ptr() as *const c_char) }.to_bytes();
        name.strip_prefix(b"_")
    }

    /// Finds `names` among the symbols this image defines: each one's address in this process.
    fn find(&self, names: &[&'static str]) -> HashMap<&'static str, usize> {
        let wanted: HashMap<&[u8], &'static str> = names.iter().map(|n| (n.as_bytes(), *n)).collect();
        let defined = |s: &&Nlist| s.kind & N_STAB == 0 && s.kind & N_TYPE == N_SECT;
        let mut found = HashMap::new();
        for symbol in self.symbols.iter().filter(defined) {
            if let Some(name) = self.name(symbol).and_then(|n| wanted.get(n)) {
                found.entry(*name).or_insert(self.slide.wrapping_add(symbol.value as usize));
            }
        }
        found
    }
}

/// Finds `names` in the running program's executable: each found name's address in this process.
pub fn lookup(names: &[&'static str]) -> HashMap<&'static str, usize> {
    // SAFETY: the main executable's own tables, mapped for the life of the process.
    unsafe { Image::main() }.map(|image| image.find(names)).unwrap_or_default()
}

/// Writes `value` into the word at `addr`, read-only or not (its page is made the process's own and writable first, and
/// left so); whether it could be written. The word must lie in this process's mapped memory.
pub fn write_word(addr: usize, value: usize) -> bool {
    // SAFETY: sysconf has no preconditions.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as usize;
    let start = addr & !(page - 1);
    // SAFETY: the page is mapped (the caller read the word from the executable's own data); one aligned word is written once
    // it is writable.
    unsafe {
        if vm_protect(mach_task_self_, start, page, 0, WRITABLE_COPY) != 0 {
            return false;
        }
        std::ptr::write_volatile(addr as *mut usize, value);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_symbol_of_the_test_binary_itself() {
        let found = lookup(&["main", "no_such_symbol_here"]);
        assert!(found["main"] > 0x1_0000_0000, "past the zero page, where an executable is mapped");
        assert!(!found.contains_key("no_such_symbol_here"));
    }

    #[test]
    fn a_read_only_word_can_be_written() {
        // (An address, as in a virtual table: that lies with the read-only data. A bare number would lie with the code, in a
        // page that cannot be run any more once it is written to.)
        static WORD: fn(&[&'static str]) -> HashMap<&'static str, usize> = lookup;
        assert!(write_word(&raw const WORD as usize, 8));
        // SAFETY: a static's own address, read as the number that was written there.
        assert_eq!(unsafe { std::ptr::read_volatile((&raw const WORD).cast::<usize>()) }, 8);
    }
}
