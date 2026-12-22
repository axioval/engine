# Glossary of the German messages

The German message catalogues (`crates/**/messages/de.json`,
[ADR 0007](./adr-0007.md)) use one German term for each English one, the
terms of German building regulations and standards where there are any. Keep
to it when you add or change an entry, and add a term here when a new
subject needs one. The [authoring catalogue](./catalogue.md) names
parameters and measured values with the same words.

| English | German |
| --- | --- |
| clear height | lichte Höhe |
| clear width | lichte Breite |
| headroom | Durchgangshöhe |
| storey | Geschoss |
| storey elevation | Geschosshöhenlage |
| level | Ebene |
| space | Raum |
| zone | Zone |
| compartment | Brandabschnitt (Brandschutz), sonst Abschnitt |
| envelope (of a building) | Gebäudehülle |
| external wall | Außenwand |
| facade | Fassade |
| wall, slab, roof, column, beam | Wand, Decke, Dach, Stütze, Träger |
| sill height | Brüstungshöhe |
| reveal | Laibung |
| lining, threshold (of a door) | Zarge, Schwelle |
| opening, opening area | Öffnung, Öffnungsfläche |
| host (of an opening) | Wirtsbauteil |
| door leaf, door swing | Türflügel, Türaufschlag |
| stair, flight | Treppe, Treppenlauf |
| ramp, run (of a ramp) | Rampe, Rampenlauf |
| tread | Trittstufe |
| riser as a part | Setzstufe |
| riser as a height, number of risers | Steigung, Anzahl der Steigungen |
| going | Auftritt |
| nosing | Unterschneidung (the overhang), Stufenvorderkante (the edge) |
| winder | gewendelte Stufe, Wendelstufe |
| step length 2r + g | Schrittmaß 2s + a |
| landing | Podest |
| handrail | Handlauf |
| guard, barrier | Umwehrung |
| walking line, walking surface | Lauflinie, Lauffläche |
| escape route, exit, travel distance | Rettungsweg, Ausgang, Weglänge |
| direction of escape | Fluchtrichtung |
| accessible route | barrierefreier Weg |
| passing space | Begegnungsfläche |
| free floor | freie Bodenfläche |
| free space at a stair or ramp | Bewegungsfläche |
| turning circle | Wendekreis |
| obstacle | Hindernis |
| corridor | Flur |
| parking bay, aisle | Stellplatz, Fahrgasse |
| light well | Lichtschacht |
| setback | Abstandsfläche; Abstand |
| plan, in plan | Grundriss, im Grundriss |
| plan area | Grundfläche |
| footprint | Grundrissfläche |
| gross floor area | Brutto-Grundfläche |
| elevation (a height) | Höhenlage, Höhe |
| elevation (a view) | Ansicht |
| outline | Umriss |
| body, solid, mesh | Körper, Volumenkörper, Netz |
| face, edge | Fläche, Kante |
| tessellated, chord deviation | tesselliert, Sehnenabweichung |
| bounding box | Begrenzungsquader |
| placement, frame | Platzierung, Koordinatensystem |
| map conversion | Kartenumrechnung |
| clash, penetration, overlap, contact | Kollision, Durchdringung, Überlappung, Kontakt |
| clearance (kept free), component clearance | Freiraum, Mindestabstand |
| gap (between parts), distance | Lücke, Abstand |
| material layer, presentation layer | Materialschicht, Darstellungslayer |
| alignment, station, cant, gradient | Trasse, Station, Überhöhung, Längsneigung |
| slope; fall (drainage), drain | Neigung; Gefälle, Ablauf |
| terrain | Gelände |
| port, flow direction (building services) | Anschluss, Fließrichtung |
| city model, level of detail | Stadtmodell, Detaillierungsgrad |
| point cloud, scan | Punktwolke, Scan |
| finding, not evaluated | Befund, nicht ausgewertet |
| undecided | nicht entscheidbar; als Zustand: unentschieden |
| straddles the bound | liegt beiderseits der Grenze |
| required, allowed | gefordert (oder erforderlich), zulässig |
| bound, limit row | Grenze, Grenzwertzeile |
| is not stated, states no X | ist nicht angegeben, gibt kein X an |
| evidence | Nachweis |
| source, discipline | Quelle, Fachdisziplin |
| service is not registered | Dienst ist nicht registriert |
| rule, ruleset, selector, selection | Regel, Regelwerk, Selektor, Auswahl |
| capability, template | Prüffunktion, Vorlage |
| property, property set, quantity | Eigenschaft, Eigenschaftssatz, Größe |
| object, type object, occurrence, counterpart, anchor | Objekt, Typobjekt, Exemplar, Gegenstück, Bezugsobjekt |
| table, row, column; catalogue | Tabelle, Zeile, Spalte; Katalog |
| host (an application) | Host-Anwendung |
| budget (of computation) | Rechenbudget |

## Style

- Terse and impersonal, as a checking authority writes: "Podest (oben) ist
  1,1 m tief; gefordert: mindestens 1,2 m". Begin in lower case unless the
  first word is a noun.
- A placeholder cannot be inflected. Put it where a nominative or a
  bracketed remark fits: after a colon, in brackets, after "für" or "bei"
  where it is an identifier. `{why}`, `{error}` and `{reason}` hold whole
  clauses.
- A fragment (`; +{n} more`, `at least {x}`) is put into other sentences.
  Look at where it is used and keep its case and its outer spaces.
- `{count|Objekt|Objekte}` prints the first word where the number `{count}`
  is 1 and the second otherwise; it does not print the number.
- What stands in backticks is an identifier and stays: parameters, IFC
  names, codes. Capability names (`horizontal-guard: …`) stay too.
- Numbers get their decimal comma by themselves. Write one that is part of
  the text with a comma, and `%` after a space.
