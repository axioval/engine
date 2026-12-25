# `axioval-citygml`

CityGML 2.0 and 3.0 read into `axioval-city`'s model (#543). One reader for
both: 3.0 names some properties differently and bounds spaces, and a document
mixing the two is refused.

- `src/xml.rs` reads the document defensively: UTF-8, elements told by
  namespace (never by prefix), no document type and so no entity, bounds on
  depth and attributes. Never add an entity, a DTD or an external fetch.
- `src/geometry.rs` reads GML geometry over shared vertices, equal numbers
  being one vertex. `xlink:href` is followed within the document only;
  `Reader::within` refuses a reference leading back, and the faces read are
  bounded by the document's size, since references of references multiply. A
  kind of geometry not read leaves its object without a shape
  (`StatedKind::Unread`), never as one stated without a body; what is wrong
  refuses the document.
- `src/objects.rs` maps features onto CityJSON's object types. Walls, roofs,
  doors and traffic areas are bounding surfaces: their faces join the object
  where none of its own geometries states them (`Levels::finish`). A feature
  without `gml:id` is named by its place in the document, and noted. A
  traffic space's own volume is air (`is_air`), never the road's.
- `src/attributes.rs`: a measure is a quantity or unreadable, never a bare
  number.
- Every `srsName` of the document must state one system
  (`src/model.rs`, `Survey`); a template's own coordinates have none.
- `src/zoning_plan.rs` reads zoning plans as the engine's context zones (#603).
  `openbim-xplanung` owns the format, its versions and code lists; here is only
  which features are zones, under which neutral key each value goes, and what
  is not read. Never read a value that does not hold outright (alternative
  roofs, an event, another height datum, a note), and count what is no zone in
  `passed_over`, never drop or refuse it.
- What a city model means (types, levels of detail, services) belongs in
  `axioval-city`, never here. No IFC crate, no geometry kernel
  (`SIDELESS_ADAPTERS` in `scripts/architecture.py`).

Run `cargo test -p axioval-citygml`. With `CITYGML_EXAMPLES` naming a
directory of checkouts (`opengeospatial/CityGML-3.0Encodings`,
`citygml4j/citygml4j`), `cargo test -p axioval-citygml -- --ignored corpus`
also reads every example published there. Never add their files here.
