//! The framing: header, section table, sections.

use std::borrow::Cow;
use std::cell::RefCell;
use std::io::{Read, Seek, SeekFrom};

use crate::Error;

/// The first eight bytes of every file. A transfer that changes line ends or
/// strips the high bit damages them, so it is noticed at once.
pub const MAGIC: [u8; 8] = *b"\x89AXB\r\n\x1a\n";
/// The major version written, and the only one read.
pub const MAJOR: u16 = 1;
/// The minor version written. A file of a newer one is read under the rules
/// for what is not known.
pub const MINOR: u16 = 0;
/// The section flag saying that a reader not knowing the kind may go on
/// without the section.
pub const SKIPPABLE: u32 = 1;

const HEADER: usize = 32;
const ENTRY: usize = 32;
/// Every section starts at a multiple of this.
const ALIGNMENT: u64 = 8;

/// What a section holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u32)]
#[non_exhaustive]
pub enum Kind {
    /// The counts of the report, to read without it.
    Summary = 1,
    /// A report.
    Report = 2,
    /// What a check records beside its report.
    Check = 3,
    /// A definition package.
    Definitions = 4,
    /// A ruleset.
    Ruleset = 5,
    /// Report tables that travel without a report.
    Tables = 6,
    /// What is known of each mesh.
    Meshes = 7,
    /// One mesh's vertices.
    Positions = 8,
    /// One mesh's triangles.
    Triangles = 9,
}

impl Kind {
    const ALL: [Self; 9] = [
        Self::Summary,
        Self::Report,
        Self::Check,
        Self::Definitions,
        Self::Ruleset,
        Self::Tables,
        Self::Meshes,
        Self::Positions,
        Self::Triangles,
    ];

    /// The kind numbered `code`, when this version knows it.
    #[must_use]
    pub fn from_code(code: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| *kind as u32 == code)
    }

    /// Whether a file holds at most one section of this kind.
    fn is_single(self) -> bool {
        !matches!(
            self,
            Self::Definitions | Self::Ruleset | Self::Positions | Self::Triangles
        )
    }

    fn name(self) -> &'static str {
        match self {
            Self::Summary => "summary",
            Self::Report => "report",
            Self::Check => "check record",
            Self::Definitions => "definitions",
            Self::Ruleset => "ruleset",
            Self::Tables => "tables",
            Self::Meshes => "mesh list",
            Self::Positions => "mesh positions",
            Self::Triangles => "mesh triangles",
        }
    }
}

/// One entry of the section table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    /// The kind's number; see [`Kind::from_code`].
    pub kind: u32,
    /// Its place among the sections of its kind, from 0.
    pub ordinal: u32,
    /// Where it starts in the file, a multiple of 8.
    pub offset: u64,
    /// Its length in bytes, without the padding after it.
    pub length: u64,
    /// The CRC-32 of its bytes.
    pub checksum: u32,
    /// [`SKIPPABLE`] or 0.
    pub flags: u32,
}

impl Section {
    /// The section in words, such as `definitions 0`.
    #[must_use]
    pub fn name(&self) -> String {
        match Kind::from_code(self.kind) {
            Some(kind) if kind.is_single() => format!("the {}", kind.name()),
            Some(kind) => format!("{} {}", kind.name(), self.ordinal),
            None => format!("section {} of unknown kind {}", self.ordinal, self.kind),
        }
    }

    /// Where the next section starts.
    fn end(&self) -> Option<u64> {
        self.offset
            .checked_add(self.length)?
            .checked_next_multiple_of(ALIGNMENT)
    }
}

/// What a reader accepts at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Sections in one file.
    pub max_sections: u32,
    /// Bytes in one section.
    pub max_section_bytes: u64,
    /// Bounds of each CBOR section.
    pub cbor: axioval_cbor::Limits,
}

impl Default for Limits {
    /// 2^21 sections (a million meshes), 4 GiB each, and the CBOR reader's
    /// own bounds.
    fn default() -> Self {
        Self {
            max_sections: 1 << 21,
            max_section_bytes: 1 << 32,
            cbor: axioval_cbor::Limits::default(),
        }
    }
}

/// Where a [`Container`] reads its bytes from.
pub trait Source {
    /// How many bytes there are.
    ///
    /// # Errors
    ///
    /// When the source cannot tell.
    fn length(&self) -> Result<u64, Error>;

    /// The `length` bytes at `offset`; an error when they are not there.
    ///
    /// # Errors
    ///
    /// When they are not there or cannot be read.
    fn bytes(&self, offset: u64, length: u64) -> Result<Cow<'_, [u8]>, Error>;
}

fn past_end() -> Error {
    Error::malformed("bytes past the end of the file are named")
}

impl Source for &[u8] {
    fn length(&self) -> Result<u64, Error> {
        Ok(self.len() as u64)
    }

    fn bytes(&self, offset: u64, length: u64) -> Result<Cow<'_, [u8]>, Error> {
        let start = usize::try_from(offset).map_err(|_| past_end())?;
        let length = usize::try_from(length).map_err(|_| past_end())?;
        self.get(start..)
            .and_then(|rest| rest.get(..length))
            .map(Cow::Borrowed)
            .ok_or_else(past_end)
    }
}

/// A [`Source`] reading only what is asked for from something seekable.
#[derive(Debug)]
pub struct InFile<R>(RefCell<R>);

impl<R: Read + Seek> Source for InFile<R> {
    fn length(&self) -> Result<u64, Error> {
        Ok(self.0.borrow_mut().seek(SeekFrom::End(0))?)
    }

    fn bytes(&self, offset: u64, length: u64) -> Result<Cow<'_, [u8]>, Error> {
        let mut reader = self.0.borrow_mut();
        reader.seek(SeekFrom::Start(offset))?;
        // Grows as bytes arrive, whatever `length` promises.
        let mut bytes = Vec::new();
        reader.by_ref().take(length).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != length {
            return Err(past_end());
        }
        Ok(Cow::Owned(bytes))
    }
}

/// An open file: its section table, checked, and access to each section.
#[derive(Debug)]
pub struct Container<S> {
    source: S,
    minor: u16,
    sections: Vec<Section>,
    limits: Limits,
}

impl<'a> Container<&'a [u8]> {
    /// Opens the file whose bytes are `bytes`, under the default [`Limits`].
    /// Sections are borrowed from it, so a memory-mapped file is read in
    /// place.
    ///
    /// # Errors
    ///
    /// When the header or the section table breaks a rule of the format. The
    /// sections themselves are checked when they are read, or all at once by
    /// [`Container::verify`].
    pub fn read(bytes: &'a [u8]) -> Result<Self, Error> {
        Self::with_limits(bytes, Limits::default())
    }
}

impl<R: Read + Seek> Container<InFile<R>> {
    /// Opens a file by its header and section table alone, under the default
    /// [`Limits`]; each section is read when it is asked for.
    ///
    /// # Errors
    ///
    /// As [`Container::read`], and when `file` cannot be read.
    pub fn open(file: R) -> Result<Self, Error> {
        Self::with_limits(InFile(RefCell::new(file)), Limits::default())
    }
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    let mut word = [0; 4];
    word.copy_from_slice(&bytes[at..at + 4]);
    u32::from_le_bytes(word)
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    let mut word = [0; 8];
    word.copy_from_slice(&bytes[at..at + 8]);
    u64::from_le_bytes(word)
}

impl<S: Source> Container<S> {
    /// Opens `source` under `limits`.
    ///
    /// # Errors
    ///
    /// As [`Container::read`].
    pub fn with_limits(source: S, limits: Limits) -> Result<Self, Error> {
        let actual = source.length()?;
        let known = actual.min(HEADER as u64);
        let (minor, count, table_checksum) = {
            let header = source.bytes(0, known)?;
            let magic = header.len().min(MAGIC.len());
            if header[..magic] != MAGIC[..magic] || magic == 0 {
                return Err(Error::NotThisFormat);
            }
            if header.len() < HEADER {
                return Err(Error::malformed("the file ends inside its header"));
            }
            // The version comes first: another major version may lay out
            // everything after it differently.
            let (major, minor) = (u16_at(&header, 8), u16_at(&header, 10));
            if major != MAJOR {
                return Err(Error::Version { major, minor });
            }
            if crc32fast::hash(&header[..28]) != u32_at(&header, 28) {
                return Err(Error::Checksum("the header".into()));
            }
            let stated = u64_at(&header, 16);
            if stated != actual {
                return Err(Error::Length { stated, actual });
            }
            (minor, u32_at(&header, 12), u32_at(&header, 24))
        };
        if count > limits.max_sections {
            return Err(Error::Limit {
                what: "the number of sections",
                value: count.into(),
                limit: limits.max_sections.into(),
            });
        }
        let table = source.bytes(HEADER as u64, u64::from(count) * ENTRY as u64)?;
        if crc32fast::hash(&table) != table_checksum {
            return Err(Error::Checksum("the section table".into()));
        }
        let sections = sections(&table, actual, &limits)?;
        drop(table);
        Ok(Self {
            source,
            minor,
            sections,
            limits,
        })
    }

    /// The minor version of the format the file was written in.
    #[must_use]
    pub fn minor(&self) -> u16 {
        self.minor
    }

    /// Every section, in file order.
    #[must_use]
    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    pub(crate) fn limits(&self) -> &Limits {
        &self.limits
    }

    /// The section of `kind` at `ordinal`.
    #[must_use]
    pub fn section(&self, kind: Kind, ordinal: u32) -> Option<Section> {
        let key = (kind as u32, ordinal);
        self.sections
            .binary_search_by_key(&key, |section| (section.kind, section.ordinal))
            .ok()
            .map(|index| self.sections[index])
    }

    /// How many sections of `kind` there are.
    #[must_use]
    pub fn count(&self, kind: Kind) -> u32 {
        let of = |code: u32| self.sections.partition_point(|section| section.kind < code);
        u32::try_from(of(kind as u32 + 1) - of(kind as u32)).unwrap_or(u32::MAX)
    }

    /// The bytes of `section`, its checksum and the padding after it
    /// checked. Of a file in memory they are borrowed and start at a
    /// multiple of 8 from its start.
    ///
    /// # Errors
    ///
    /// When they are damaged or cannot be read.
    pub fn bytes(&self, section: Section) -> Result<Cow<'_, [u8]>, Error> {
        let end = section.end().ok_or_else(past_end)?;
        let bytes = self.source.bytes(section.offset, section.length)?;
        if crc32fast::hash(&bytes) != section.checksum {
            return Err(Error::Checksum(section.name()));
        }
        let after = section.offset + section.length;
        if self
            .source
            .bytes(after, end - after)?
            .iter()
            .any(|&byte| byte != 0)
        {
            return Err(Error::malformed(format!(
                "the padding after {} is not zero",
                section.name()
            )));
        }
        Ok(bytes)
    }

    /// Checks the checksum of every section and all padding: with the
    /// checks made on opening, every byte of the file.
    ///
    /// # Errors
    ///
    /// At the first section that is damaged.
    pub fn verify(&self) -> Result<(), Error> {
        self.sections
            .iter()
            .try_for_each(|&section| self.bytes(section).map(drop))
    }
}

/// The entries of `table`, held to the one layout a file has: ordered,
/// numbered from 0, end to end.
fn sections(table: &[u8], file: u64, limits: &Limits) -> Result<Vec<Section>, Error> {
    let mut sections: Vec<Section> = Vec::with_capacity(table.len() / ENTRY);
    let mut next = (HEADER + table.len()) as u64;
    for entry in table.as_chunks::<ENTRY>().0 {
        let section = Section {
            kind: u32_at(entry, 0),
            ordinal: u32_at(entry, 4),
            offset: u64_at(entry, 8),
            length: u64_at(entry, 16),
            checksum: u32_at(entry, 24),
            flags: u32_at(entry, 28),
        };
        let expected = match sections.last() {
            Some(last) if last.kind == section.kind => last.ordinal.checked_add(1),
            Some(last) if last.kind > section.kind => {
                return Err(Error::malformed("the sections are not in order of kind"));
            }
            _ => Some(0),
        };
        if expected != Some(section.ordinal) {
            return Err(Error::malformed(format!(
                "the sections of kind {} are not numbered from 0",
                section.kind
            )));
        }
        match (Kind::from_code(section.kind), section.flags) {
            (Some(kind), 0) if kind.is_single() && section.ordinal > 0 => {
                return Err(Error::malformed(format!(
                    "{} is there twice",
                    section.name()
                )));
            }
            (Some(_), 0) | (None, SKIPPABLE) => {}
            (None, 0) => return Err(Error::UnknownSection(section.kind)),
            (_, flags) => {
                return Err(Error::malformed(format!(
                    "{} has the flags {flags:#x}",
                    section.name()
                )));
            }
        }
        if section.length > limits.max_section_bytes {
            return Err(Error::Limit {
                what: "the length of a section",
                value: section.length,
                limit: limits.max_section_bytes,
            });
        }
        if section.offset != next {
            return Err(Error::malformed(format!(
                "{} does not start where the one before it ends",
                section.name()
            )));
        }
        next = section
            .end()
            .filter(|&end| end <= file)
            .ok_or_else(past_end)?;
        sections.push(section);
    }
    if next != file {
        return Err(Error::malformed("bytes follow the last section"));
    }
    Ok(sections)
}

/// A section to write.
pub(crate) struct Part<'a> {
    pub kind: u32,
    pub ordinal: u32,
    pub flags: u32,
    pub bytes: Cow<'a, [u8]>,
}

/// The file holding `parts`, which must be in order of kind and ordinal.
pub(crate) fn write(parts: &[Part<'_>]) -> Result<Vec<u8>, Error> {
    let too_large = || Error::Contents("the contents are too large for one file".into());
    let count = u32::try_from(parts.len()).map_err(|_| too_large())?;
    let mut offset = HEADER + parts.len() * ENTRY;
    let mut table = Vec::with_capacity(parts.len() * ENTRY);
    for part in parts {
        table.extend(part.kind.to_le_bytes());
        table.extend(part.ordinal.to_le_bytes());
        table.extend((offset as u64).to_le_bytes());
        table.extend((part.bytes.len() as u64).to_le_bytes());
        table.extend(crc32fast::hash(&part.bytes).to_le_bytes());
        table.extend(part.flags.to_le_bytes());
        offset = (offset + part.bytes.len()).next_multiple_of(8);
    }
    let mut out = Vec::with_capacity(offset);
    out.extend(MAGIC);
    out.extend(MAJOR.to_le_bytes());
    out.extend(MINOR.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend((offset as u64).to_le_bytes());
    out.extend(crc32fast::hash(&table).to_le_bytes());
    out.extend(crc32fast::hash(&out).to_le_bytes());
    out.extend(table);
    for part in parts {
        out.extend_from_slice(&part.bytes);
        out.resize(out.len().next_multiple_of(8), 0);
    }
    Ok(out)
}
