//! Prepared bodies as bytes, for a file the next process reads them from
//! (#709).
//!
//! A number is written by its bits, so a body read is the body written. Every
//! type is taken apart field by field: a field added later does not compile
//! until it is written. What has no written form is not kept, or, as an exact
//! boundary, told to be built again. The form has no version: the key the bytes
//! go by names the program.

use axiolid_core::{Point3, Vec3};
use axiolid_mesh::{NormalAttribute, TriMesh};
use axioval_axiolid::VerticalExtentBounds;
use axioval_ir::ObjectId;
use axioval_ir::wording::Noted;
use ifc_geometry::lower::AppliedReason;

use super::prepared::{Prepared, Unmeasured, names_records};
use super::records::Content;
use super::{Bodiless, Body, Boundary, Extent, Fit, applied_reason};

/// `prepared` of `id` from the records `from`, with how its messages are
/// composed; `None` where it holds something without a written form.
pub(super) fn written(
    prepared: &Prepared,
    notes: Option<&Noted>,
    id: &ObjectId,
    from: &Content,
) -> Option<Vec<u8>> {
    let mut to = Vec::new();
    // What names records holds for the same numbers in a file of the same name.
    if names_records(prepared) {
        to.push(1);
        to.extend(from.numbers);
        text(&mut to, &id.source.document);
    } else {
        to.push(0);
    }
    match notes {
        None => to.push(0),
        Some(notes) => {
            to.push(1);
            text(&mut to, &serde_json::to_string(notes).ok()?);
        }
    }
    match prepared {
        Prepared::Void(Ok((mesh, fit))) => {
            to.push(0);
            write_mesh(&mut to, mesh)?;
            write_fit(&mut to, *fit);
        }
        Prepared::Void(Err(reason)) => {
            to.push(1);
            text(&mut to, reason);
        }
        Prepared::Body(body, open) => {
            to.push(2);
            write_body(&mut to, body)?;
            option(&mut to, open.as_ref(), |to, open| count(to, *open));
        }
        Prepared::Bodiless(why, stated) => {
            to.push(3);
            match why {
                Bodiless::Shapeless => to.push(0),
                Bodiless::Shapes(shapes) => {
                    to.push(1);
                    count(&mut to, shapes.len());
                    for shape in shapes {
                        text(&mut to, shape);
                    }
                }
            }
            option(&mut to, stated.as_ref(), write_extent);
        }
        Prepared::Unmeasured(unmeasured) => {
            to.push(4);
            let Unmeasured {
                reason,
                bounds,
                enclosure,
            } = &**unmeasured;
            text(&mut to, reason);
            option(&mut to, bounds.as_ref(), |to, bounds| {
                count(to, bounds.len());
                for bound in bounds {
                    write_extent(to, bound);
                }
            });
            match enclosure {
                None => to.push(0),
                Some((body, corners)) => {
                    to.push(1);
                    write_body(&mut to, body)?;
                    count(&mut to, corners.len());
                    for corner in corners {
                        numbers(&mut to, corner);
                    }
                }
            }
        }
        Prepared::Cut(cut) => match &**cut {
            Ok(None) => to.push(5),
            Ok(Some(body)) => {
                to.push(6);
                write_body(&mut to, body)?;
            }
            Err(reason) => {
                to.push(7);
                text(&mut to, reason);
            }
        },
        // That there is none took as long to find out as one takes to build.
        Prepared::Boundary(None) => to.push(8),
        Prepared::Boundary(Some(_)) => return None,
    }
    Some(to)
}

/// What [`written`] wrote, whether its exact boundary has to be built again,
/// and how its messages are composed; `None` where it does not hold for `id`
/// and the records `from`.
pub(super) fn read(
    bytes: &[u8],
    id: &ObjectId,
    from: &Content,
) -> Option<((Prepared, bool), Option<Noted>)> {
    let mut bytes = From(bytes);
    let bytes = &mut bytes;
    if bytes.flag()? && (bytes.take(32)? != from.numbers || bytes.text()? != id.source.document) {
        return None;
    }
    let notes = if bytes.flag()? {
        Some(serde_json::from_str(bytes.text()?).ok()?)
    } else {
        None
    };
    let mut built = false;
    let prepared = match bytes.byte()? {
        0 => Prepared::Void(Ok((bytes.mesh()?, bytes.fit()?))),
        1 => Prepared::Void(Err(bytes.text()?.to_owned())),
        2 => {
            let body = bytes.body(id, &mut built)?;
            Prepared::Body(Box::new(body), bytes.option(From::count)?)
        }
        3 => {
            let why = if bytes.flag()? {
                Bodiless::Shapes(bytes.list(|from| from.text().map(str::to_owned))?)
            } else {
                Bodiless::Shapeless
            };
            Prepared::Bodiless(why, bytes.option(From::extent)?)
        }
        4 => Prepared::Unmeasured(Box::new(Unmeasured {
            reason: bytes.text()?.to_owned(),
            bounds: bytes.option(|from| from.list(From::extent))?,
            enclosure: bytes.option(|from| {
                let mut built = false;
                let body = from.body(id, &mut built)?;
                let corners = from.list(From::numbers)?;
                (!built).then_some((body, corners))
            })?,
        })),
        5 => Prepared::Cut(Box::new(Ok(None))),
        6 => Prepared::Cut(Box::new(Ok(Some(bytes.body(id, &mut built)?)))),
        7 => Prepared::Cut(Box::new(Err(bytes.text()?.to_owned()))),
        8 => Prepared::Boundary(None),
        _ => return None,
    };
    bytes.0.is_empty().then_some(((prepared, built), notes))
}

fn count(to: &mut Vec<u8>, count: usize) {
    to.extend((count as u64).to_le_bytes());
}

fn text(to: &mut Vec<u8>, text: &str) {
    count(to, text.len());
    to.extend(text.as_bytes());
}

fn numbers(to: &mut Vec<u8>, numbers: &[f64]) {
    for number in numbers {
        to.extend(number.to_bits().to_le_bytes());
    }
}

fn option<T>(to: &mut Vec<u8>, of: Option<&T>, write: impl FnOnce(&mut Vec<u8>, &T)) {
    to.push(u8::from(of.is_some()));
    if let Some(of) = of {
        write(to, of);
    }
}

fn write_extent(to: &mut Vec<u8>, (low, high): &Extent) {
    numbers(to, low);
    numbers(to, high);
}

fn write_fit(to: &mut Vec<u8>, fit: Fit) {
    match fit {
        Fit::Exact => to.push(0),
        Fit::Within(deviation) => {
            to.push(1);
            numbers(to, &[deviation]);
        }
    }
}

fn write_indices(to: &mut Vec<u8>, indices: &[u32]) {
    count(to, indices.len());
    for index in indices {
        to.extend(index.to_le_bytes());
    }
}

fn write_mesh(to: &mut Vec<u8>, mesh: &TriMesh) -> Option<()> {
    let TriMesh {
        positions,
        indices,
        normals,
        attributes,
    } = mesh;
    if !attributes.is_empty() {
        return None;
    }
    count(to, positions.len());
    for position in positions {
        numbers(to, &position.to_array());
    }
    write_indices(to, indices);
    option(to, normals.as_ref(), |to, normals| {
        let NormalAttribute { values, indices } = normals;
        count(to, values.len());
        for value in values {
            numbers(to, &value.to_array());
        }
        option(to, indices.as_ref(), |to, indices| {
            write_indices(to, indices);
        });
    });
    Some(())
}

fn write_body(to: &mut Vec<u8>, body: &Body) -> Option<()> {
    let Body {
        mesh,
        fit,
        boundary,
        height,
        applied,
        taken,
    } = body;
    if !taken.is_empty() {
        return None;
    }
    write_mesh(to, mesh)?;
    write_fit(to, *fit);
    to.push(match boundary {
        Boundary::None => 0,
        Boundary::Later => 1,
        Boundary::Built(_) => 2,
    });
    option(to, height.as_ref(), |to, height| {
        let VerticalExtentBounds { outer, inner } = height;
        numbers(to, &[outer.0, outer.1]);
        option(to, inner.as_ref(), |to, inner| {
            numbers(to, &[inner.0, inner.1]);
        });
    });
    count(to, applied.len());
    for (opening, reason) in applied {
        text(to, &opening.local_id);
        text(to, reason);
    }
    Some(())
}

/// What is left to read.
struct From<'a>(&'a [u8]);

impl<'a> From<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(taken)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|byte| byte[0])
    }

    fn flag(&mut self) -> Option<bool> {
        match self.byte()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    fn count(&mut self) -> Option<usize> {
        usize::try_from(u64::from_le_bytes(self.take(8)?.try_into().ok()?)).ok()
    }

    fn text(&mut self) -> Option<&'a str> {
        let length = self.count()?;
        std::str::from_utf8(self.take(length)?).ok()
    }

    fn numbers<const N: usize>(&mut self) -> Option<[f64; N]> {
        let mut numbers = [0.0; N];
        for number in &mut numbers {
            *number = f64::from_bits(u64::from_le_bytes(self.take(8)?.try_into().ok()?));
        }
        Some(numbers)
    }

    /// `None` where it cannot be read, `Some(None)` where there is none.
    #[allow(clippy::option_option)]
    fn option<T>(&mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<Option<T>> {
        if self.flag()? {
            read(self).map(Some)
        } else {
            Some(None)
        }
    }

    fn list<T>(&mut self, mut read: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.count()?;
        // Each takes a byte at least: a count is never taken for its word.
        if count > self.0.len() {
            return None;
        }
        (0..count).map(|_| read(self)).collect()
    }

    fn extent(&mut self) -> Option<Extent> {
        Some((self.numbers()?, self.numbers()?))
    }

    fn fit(&mut self) -> Option<Fit> {
        Some(if self.flag()? {
            let [deviation] = self.numbers()?;
            Fit::Within(deviation)
        } else {
            Fit::Exact
        })
    }

    fn index(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn mesh(&mut self) -> Option<TriMesh> {
        Some(TriMesh {
            positions: self.list(|from| from.numbers().map(Point3::from_array))?,
            indices: self.list(Self::index)?,
            normals: self.option(|from| {
                Some(NormalAttribute {
                    values: from.list(|from| from.numbers().map(Vec3::from_array))?,
                    indices: from.option(|from| from.list(Self::index))?,
                })
            })?,
            attributes: Vec::new(),
        })
    }

    fn body(&mut self, of: &ObjectId, built: &mut bool) -> Option<Body> {
        Some(Body {
            mesh: self.mesh()?,
            fit: self.fit()?,
            boundary: match self.byte()? {
                0 => Boundary::None,
                1 => Boundary::Later,
                2 => {
                    *built = true;
                    Boundary::None
                }
                _ => return None,
            },
            height: self.option(|from| {
                let [low, high] = from.numbers()?;
                let inner = from.option(From::numbers)?;
                Some(VerticalExtentBounds {
                    outer: (low, high),
                    inner: inner.map(|[bottom, top]| (bottom, top)),
                })
            })?,
            applied: self.list(|from| {
                let opening = ObjectId::new(of.source.clone(), from.text()?).ok()?;
                let reason = applied_reason(AppliedReason::ReferenceRepresentationOnly)?;
                (from.text()? == reason).then_some((opening, reason))
            })?,
            taken: Vec::new(),
        })
    }
}
