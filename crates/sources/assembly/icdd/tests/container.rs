//! Containers written and read back, and containers of other origin.

use std::collections::BTreeMap;
use std::io::{Cursor, Read as _, Write as _};

use axioval_icdd::{
    Container, ContainerDocument, ContainerReader, IcddContainerReader as _, Identifier, Limits,
    Link, LinkElement, Linkset, Place, ReadError, WriteError,
};
use zip::write::SimpleFileOptions;

const CT: &str = "https://standards.iso.org/iso/21597/-1/ed-1/en/Container#";
const LS: &str = "https://standards.iso.org/iso/21597/-1/ed-1/en/Linkset#";

fn sample() -> Container {
    let model = ContainerDocument::internal("models/Prüfung & 1.ifc", "ifc", "text/plain", {
        b"ISO-10303-21;".to_vec()
    })
    .described("  a model <with> \"marks\"  ");
    let place = |place| ContainerDocument {
        name: Some("other".into()),
        description: None,
        filetype: Some("pdf".into()),
        format: None,
        place,
    };
    let query = Identifier::Query {
        language: "SPARQL".into(),
        expression: "SELECT ?x WHERE { ?x a <urn:x> }".into(),
    };
    Container {
        description: Some("ein Behälter".into()),
        publisher: Some("someone".into()),
        created: Some("2026-09-26T10:00:00Z".into()),
        documents: vec![
            model,
            ContainerDocument::internal("report.json", "json", "application/json", vec![]),
            place(Place::External {
                url: "https://example.org/a?b=1&c=2".into(),
            }),
            place(Place::Folder {
                foldername: "gis/Terrain".into(),
                files: BTreeMap::from([
                    ("a.shp".to_owned(), vec![1]),
                    ("sub/a.dbf".to_owned(), vec![2]),
                ]),
            }),
            place(Place::Absent {
                filename: "wanted.pdf".into(),
                requested: true,
            }),
        ],
        linksets: vec![
            Linkset {
                filename: "a.rdf".into(),
                links: vec![
                    Link::directed(
                        LinkElement::text(1, "id", "f1"),
                        vec![
                            LinkElement::text(0, "GlobalId", "0000000000000000000001"),
                            LinkElement::document(2),
                        ],
                    ),
                    Link {
                        undirected: vec![
                            LinkElement::document(0),
                            LinkElement {
                                document: 3,
                                identifier: Some(Identifier::Uri("https://example.org/#x".into())),
                            },
                            LinkElement {
                                document: 1,
                                identifier: Some(query),
                            },
                        ],
                        ..Link::default()
                    },
                ],
            },
            Linkset {
                filename: "sub/empty.rdf".into(),
                links: vec![],
            },
        ],
        ..Container::default()
    }
}

/// An archive of `files`, a name ending in `/` a folder.
fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        if name.ends_with('/') {
            writer
                .add_directory(*name, SimpleFileOptions::default())
                .unwrap();
        } else {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
    }
    writer.finish().unwrap().into_inner()
}

/// `bytes` with every file changed by `edit`; `None` leaves it out.
fn edited(bytes: &[u8], edit: impl Fn(&str, Vec<u8>) -> Option<Vec<u8>>) -> Vec<u8> {
    let mut read = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut files = Vec::new();
    for index in 0..read.len() {
        let mut file = read.by_index(index).unwrap();
        let name = String::from_utf8(file.name_raw().to_vec()).unwrap();
        let mut content = Vec::new();
        file.read_to_end(&mut content).unwrap();
        if let Some(content) = edit(&name, content) {
            files.push((name, content));
        }
    }
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, content)| (name.as_str(), content.as_slice()))
        .collect();
    archive(&files)
}

/// `sample` with `from` in the file `name` replaced by `to`.
fn replaced(name: &str, from: &str, to: &str) -> Vec<u8> {
    let bytes = sample().to_bytes().unwrap();
    edited(&bytes, |file, content| {
        if file != name {
            return Some(content);
        }
        let text = String::from_utf8(content).unwrap();
        assert!(text.contains(from), "{name} has no {from}: {text}");
        Some(text.replacen(from, to, 1).into_bytes())
    })
}

fn index(body: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ct="{CT}"
    xmlns:x="https://example.org/x#" xml:base="https://example.org/index">
  <ct:ContainerDescription rdf:ID="c">
    <ct:conformanceIndicator>ICDD-Part1-Container</ct:conformanceIndicator>
    {body}
  </ct:ContainerDescription>
</rdf:RDF>"#
    )
    .into_bytes()
}

const DOCUMENT: &str = r#"<ct:containsDocument><ct:InternalDocument rdf:ID="d">
    <ct:filename>a.txt</ct:filename></ct:InternalDocument></ct:containsDocument>"#;

#[test]
fn a_container_reads_back_equal_and_writes_the_same_bytes() {
    let container = sample();
    let bytes = container.to_bytes().unwrap();
    let read = Container::read(&bytes).unwrap();
    assert_eq!(read, container);
    assert!(read.foreign.is_empty(), "{:?}", read.foreign);
    assert_eq!(bytes, sample().to_bytes().unwrap());
    assert_eq!(read.to_bytes().unwrap(), bytes);
    // Another content is another container.
    let mut other = sample();
    other.created = None;
    assert_ne!(other.to_bytes().unwrap(), bytes);
}

#[test]
fn the_archive_has_the_layout_and_terms_of_the_standard() {
    let bytes = sample().to_bytes().unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    assert_eq!(archive.by_index(0).unwrap().name_raw(), b"index.rdf");
    for folder in [
        "Ontology resources/",
        "Payload documents/",
        "Payload triples/",
    ] {
        assert!(archive.by_name(folder).unwrap().is_dir(), "{folder}");
    }
    let mut index = String::new();
    archive
        .by_name("index.rdf")
        .unwrap()
        .read_to_string(&mut index)
        .unwrap();
    // Required of a container and of an internal document.
    for term in [
        "ct:ContainerDescription",
        "ct:conformanceIndicator",
        "ct:publishedBy",
        "ct:belongsToContainer",
        "ct:name",
        "ct:filename",
        "ct:filetype",
    ] {
        assert!(index.contains(term), "{term}: {index}");
    }
    assert!(index.contains("Container\""), "imports the ontology");
}

#[test]
fn an_assembly_names_documents_by_digest_and_joins_what_links_join() {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("assembly.icdd");
    std::fs::write(&path, sample().to_bytes().unwrap()).unwrap();
    let assembly = ContainerReader.read(path.to_str().unwrap()).unwrap();
    assert_eq!(assembly.documents().len(), 5);
    assert_eq!(assembly.documents()[1].media_type(), "application/json");
    assert_eq!(
        assembly.documents()[1].digest(),
        "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    let links: Vec<(&str, &str)> = assembly
        .links()
        .iter()
        .map(|link| (link.from(), link.to()))
        .collect();
    assert!(links.contains(&("document-2", "document-1")), "{links:?}");
    assert_eq!(assembly.links()[0].relation(), "a.rdf");
}

#[test]
fn what_the_standard_requires_is_not_left_out() {
    let refused = |edit: &dyn Fn(&mut Container)| {
        let mut container = sample();
        edit(&mut container);
        match container.to_bytes() {
            Err(WriteError::Invalid(why)) => why,
            other => panic!("{other:?}"),
        }
    };
    assert!(refused(&|c| c.publisher = None).contains("publisher"));
    assert!(refused(&|c| c.documents[0].name = None).contains("name"));
    assert!(refused(&|c| c.documents[0].filetype = None).contains("file type"));
    assert!(refused(&|c| c.created = Some("today".into())).contains("dateTime"));
    assert!(refused(&|c| c.description = Some("a\u{1}".into())).contains("control"));
    assert!(refused(&|c| c.linksets[0].links[0].to.clear()).contains("link 1"));
    assert!(refused(&|c| c.linksets[0].links[0].to[0].document = 9).contains("does not hold"));
    for name in ["../a", "/a", "a\\b", ""] {
        let why = refused(&|c| {
            c.documents[0].place = Place::Internal {
                filename: name.into(),
                bytes: vec![],
            };
        });
        assert!(why.contains("unsafe name"), "{why}");
    }
    let twice = refused(&|c| {
        let mut again = c.documents[1].clone();
        again.place = Place::Internal {
            filename: "REPORT.json".into(),
            bytes: vec![],
        };
        c.documents.push(again);
    });
    assert!(twice.contains("ignoring case"), "{twice}");
}

#[test]
fn nothing_is_written_that_would_not_be_read_back() {
    let container = sample();
    let bytes = container.to_bytes().unwrap();
    let default = Limits::default();
    for limits in [
        Limits {
            entries: 8,
            ..default
        },
        Limits {
            entry_bytes: 1_000,
            ..default
        },
        Limits {
            total_bytes: 4_000,
            ..default
        },
        Limits {
            rdf_bytes: 1_000,
            ..default
        },
        Limits {
            statements: 20,
            ..default
        },
    ] {
        assert!(
            matches!(
                container.to_bytes_within(&limits),
                Err(WriteError::Limit(_))
            ),
            "{limits:?}"
        );
        assert!(
            matches!(
                Container::read_within(&bytes, &limits),
                Err(ReadError::Limit(_))
            ),
            "{limits:?}"
        );
    }
}

#[test]
fn unsafe_and_repeated_names_are_refused() {
    let good = index(DOCUMENT);
    for name in [
        "../a.txt",
        "/a.txt",
        "Payload documents/../../a",
        "a\\b",
        "a//b",
    ] {
        let bytes = archive(&[("index.rdf", &good), (name, b"x")]);
        assert!(
            matches!(Container::read(&bytes), Err(ReadError::UnsafeName(_))),
            "{name}"
        );
    }
    let stated = index(&DOCUMENT.replace("a.txt", "../index.rdf"));
    assert!(matches!(
        Container::read(&archive(&[("index.rdf", &stated)])),
        Err(ReadError::UnsafeName(_))
    ));
    let clash = archive(&[
        ("index.rdf", &good),
        ("Payload documents/a.txt", b"x"),
        ("Payload documents/A.TXT", b"y"),
    ]);
    assert!(matches!(
        Container::read(&clash),
        Err(ReadError::DuplicateName(_))
    ));
    let nested = archive(&[
        ("index.rdf", &good),
        ("Payload documents/a.txt", b"x"),
        ("Payload documents/a.txt/b", b"y"),
    ]);
    assert!(matches!(
        Container::read(&nested),
        Err(ReadError::DuplicateName(_))
    ));
    // The very same name twice: a writer refuses it, so it is patched in.
    let mut same = archive(&[
        ("index.rdf", &good),
        ("Payload documents/a.txt", b"x"),
        ("Payload documents/b.txt", b"y"),
    ]);
    for at in 0..same.len() - 5 {
        if &same[at..at + 5] == b"b.txt" {
            same[at] = b'a';
        }
    }
    assert!(matches!(Container::read(&same), Err(ReadError::Archive(_))));
}

#[test]
fn an_entry_never_unpacks_to_more_than_it_declares() {
    let bomb = vec![0_u8; 5_000_000];
    let bytes = archive(&[
        ("index.rdf", &index(DOCUMENT)),
        ("Payload documents/a.txt", &bomb),
    ]);
    let small = Limits {
        total_bytes: 1_000_000,
        ..Limits::default()
    };
    assert!(matches!(
        Container::read_within(&bytes, &small),
        Err(ReadError::Limit(_))
    ));
    // Declared as 10 bytes, in the local and the central header alike.
    let mut lying = bytes;
    let declared = 5_000_000_u32.to_le_bytes();
    for at in 0..lying.len() - 4 {
        if lying[at..at + 4] == declared {
            lying[at..at + 4].copy_from_slice(&10_u32.to_le_bytes());
        }
    }
    let error = Container::read_within(&lying, &small).unwrap_err();
    assert!(matches!(error, ReadError::Archive(_)), "{error}");
}

#[test]
fn damaged_and_contradictory_containers_are_refused() {
    let bytes = sample().to_bytes().unwrap();
    let invalid = |bytes: &[u8]| match Container::read(bytes) {
        Err(ReadError::Invalid(why)) => why,
        other => panic!("{other:?}"),
    };
    // A changed document does not match its checksum.
    let changed = edited(&bytes, |name, content| {
        Some(if name.starts_with("Payload documents/models/") {
            b"another model".to_vec()
        } else {
            content
        })
    });
    assert!(invalid(&changed).contains("checksum"));
    let missing = edited(&bytes, |name, content| {
        (name != "Payload triples/a.rdf").then_some(content)
    });
    assert!(invalid(&missing).contains("is not in"));
    // A link to a document the index does not list, or to none.
    let links = "Payload triples/a.rdf";
    assert!(invalid(&replaced(links, "#document-3\"", "#document-9\"")).contains("does not list"));
    assert!(invalid(&replaced(links, "ls:hasDocument", "ls:other")).contains("no document"));
    // Which of two names holds is not for the reader to choose.
    let two = replaced(
        "index.rdf",
        "<ct:name>someone</ct:name>",
        "<ct:name>someone</ct:name><ct:name>another</ct:name>",
    );
    assert!(invalid(&two).contains("several"));
    assert!(invalid(&archive(&[("a.txt", b"x")])).contains("no index.rdf"));
    assert!(matches!(
        Container::read(b"no archive"),
        Err(ReadError::Archive(_))
    ));
    assert!(matches!(
        Container::read(&archive(&[("index.rdf", b"<rdf")])),
        Err(ReadError::Rdf { .. })
    ));
}

#[test]
fn every_truncation_and_bit_flip_is_refused_or_read_without_a_panic() {
    let bytes = sample().to_bytes().unwrap();
    for end in (0..bytes.len()).step_by(7) {
        assert!(Container::read(&bytes[..end]).is_err(), "cut at {end}");
    }
    for at in (0..bytes.len()).step_by(3) {
        let mut flipped = bytes.clone();
        flipped[at] ^= 0x10;
        let _ = Container::read(&flipped);
    }
}

#[test]
fn foreign_content_is_listed_and_the_rest_is_read() {
    let body = format!(
        r#"{DOCUMENT}
        <ct:versionID>1</ct:versionID>
        <x:owner>me</x:owner>
        <ct:containsDocument><x:Proxy rdf:ID="p"/></ct:containsDocument>
        <ct:containsLinkset><ct:Linkset rdf:ID="l">
          <ct:filename>l.rdf</ct:filename></ct:Linkset></ct:containsLinkset>"#
    );
    let links = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ls="{LS}"
          xmlns:x="https://example.org/x#" xml:base="https://example.org/l">
          <ls:Link><ls:hasLinkElement><ls:LinkElement>
              <ls:hasDocument rdf:resource="https://example.org/index#d"/></ls:LinkElement>
            </ls:hasLinkElement><ls:hasLinkElement><ls:LinkElement>
              <ls:hasDocument rdf:resource="https://example.org/index#d"/></ls:LinkElement>
            </ls:hasLinkElement></ls:Link>
          <x:Supersedes rdf:ID="s"/>
        </rdf:RDF>"#
    );
    // Folders and index in another case, as some tools write them.
    let bytes = archive(&[
        ("Index.rdf", &index(&body)),
        ("Payload Documents/a.txt", b"x"),
        ("Payload Documents/b.txt", b"y"),
        ("Payload Triples/l.rdf", links.as_bytes()),
        ("Payload Triples/more.ttl", b""),
        ("Ontology Resources/Container.rdf", b"not read"),
        ("Ontology Resources/Mine.rdf", b"not read"),
        ("readme.txt", b"z"),
    ]);
    let read = Container::read(&bytes).unwrap();
    assert_eq!(read.documents[0].bytes(), Some(b"x".as_slice()));
    assert_eq!(read.documents[1].place, Place::Unknown);
    assert_eq!(read.linksets[0].links[0].undirected.len(), 2);
    assert_eq!(read.ontologies.len(), 2);
    let foreign: Vec<String> = read.foreign.iter().map(ToString::to_string).collect();
    assert_eq!(
        foreign,
        [
            "Index.rdf: 1 statement(s) that a node has <https://example.org/x#owner>".to_owned(),
            format!("Index.rdf: 1 statement(s) that a node has <{CT}versionID>"),
            "Index.rdf: 1 statement(s) that a node is a <https://example.org/x#Proxy>".to_owned(),
            "Ontology resources/Mine.rdf: an ontology beyond the standard's own, not interpreted"
                .to_owned(),
            "Payload Documents/b.txt: the index does not list it".to_owned(),
            "Payload Triples/l.rdf: 1 statement(s) that a node is a \
             <https://example.org/x#Supersedes>"
                .to_owned(),
            "Payload Triples/more.ttl: the index does not list it".to_owned(),
            "readme.txt: the index does not list it".to_owned(),
        ]
    );
    // Written again it would be lost, so it is not.
    assert!(matches!(read.to_bytes(), Err(WriteError::Invalid(_))));
    assert_eq!(read, Container::read(&bytes).unwrap());
}

#[test]
fn a_document_left_out_is_listed_and_not_written_again() {
    let bytes = edited(&sample().to_bytes().unwrap(), |name, content| {
        (name != "Payload documents/report.json").then_some(content)
    });
    let mut read = Container::read(&bytes).unwrap();
    assert!(matches!(
        read.documents[1].place,
        Place::Absent {
            requested: false,
            ..
        }
    ));
    let foreign: Vec<String> = read.foreign.iter().map(ToString::to_string).collect();
    assert!(
        foreign[0].starts_with("Payload documents/report.json: the index lists it"),
        "{foreign:?}"
    );
    read.foreign.clear();
    assert!(matches!(read.to_bytes(), Err(WriteError::Invalid(_))));
}

#[test]
fn a_checksum_of_another_algorithm_and_another_part_are_said_to_be_unchecked() {
    let other = replaced("index.rdf", ">SHA-256<", ">MD5<");
    let read = Container::read(&other).unwrap();
    assert!(read.foreign[0].what.contains("not verified"));
    let part = replaced("index.rdf", "ICDD-Part1-Container", "ICDD-Part2-Container");
    let read = Container::read(&part).unwrap();
    assert!(read.foreign[0].what.contains("ICDD-Part2-Container"));
}

#[test]
fn entities_abbreviate_namespaces_and_never_multiply() {
    let with = |entities: &str, body: &str| {
        let text = String::from_utf8(index(body)).unwrap();
        let text = text.replacen(
            "<rdf:RDF",
            &format!("<!DOCTYPE rdf:RDF [{entities}]>\n<rdf:RDF"),
            1,
        );
        archive(&[
            ("index.rdf", text.as_bytes()),
            ("Payload documents/a.txt", b"x"),
        ])
    };
    let read = Container::read(&with(
        r#"<!ENTITY me "someone">"#,
        &format!("{DOCUMENT}<ct:description>&me;</ct:description>"),
    ))
    .unwrap();
    assert_eq!(read.description.as_deref(), Some("someone"));
    let long = format!(r#"<!ENTITY a "{}">"#, "a".repeat(2_000));
    for entities in [
        r#"<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;">"#,
        r#"<!ENTITY a SYSTEM "file:///etc/hostname">"#,
        r#"<!ENTITY % a "x">"#,
        &long,
    ] {
        let error = Container::read(&with(entities, DOCUMENT)).unwrap_err();
        assert!(
            matches!(error, ReadError::Rdf { .. }),
            "{entities}: {error}"
        );
    }
}

/// Containers of other origin, such as the example containers of the
/// standard's Annex A, which are under a licence that keeps them out of this
/// repository: every `.icdd` file of the folder named by
/// `AXIOVAL_ICDD_SAMPLES` is read.
#[test]
#[ignore = "needs AXIOVAL_ICDD_SAMPLES"]
fn containers_of_other_origin_are_read() {
    let folder = std::env::var("AXIOVAL_ICDD_SAMPLES").expect("AXIOVAL_ICDD_SAMPLES");
    let mut read = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "icdd") {
            continue;
        }
        let container = Container::read(&std::fs::read(&path).unwrap())
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        println!(
            "{}: {} document(s), {} link(s), {} foreign",
            path.display(),
            container.documents.len(),
            container
                .linksets
                .iter()
                .map(|set| set.links.len())
                .sum::<usize>(),
            container.foreign.len(),
        );
        for foreign in &container.foreign {
            println!("  {foreign}");
        }
        read += 1;
    }
    assert!(read > 0, "no container was read");
}
