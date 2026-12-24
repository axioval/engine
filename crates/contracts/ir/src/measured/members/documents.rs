//! The member lists `documents` and `approvals`: what an object refers to,
//! as its source states it.

use super::super::registry::en_de;
use super::super::{LocalizedText, MeasuredDescriptor, MeasuredExactness, MeasuredSubject};
use super::{MemberDescriptor, MemberField, MemberFieldKind, TRUTH, field};

const TEXT: MemberFieldKind = MemberFieldKind::Text;
const DATE: MemberFieldKind = MemberFieldKind::Date;

const fn list(
    name: &'static str,
    label: &'static [LocalizedText],
    help: &'static [LocalizedText],
) -> MeasuredDescriptor {
    MeasuredDescriptor {
        name,
        parameters: &[],
        dimension: None,
        services: &["document"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "a document, an approval or its association with the object or its type is \
             malformed, or the object has several types",
            "a date is stated and is no calendar date (that date alone)",
        ],
        label,
        help,
    }
}

const FROM_TYPE: MemberField = field(
    "from_type",
    TRUTH,
    &en_de("From the type", "Vom Typ"),
    &en_de(
        "Whether the object's type refers to it, not the object itself.",
        "Ob der Typ des Objekts darauf verweist, nicht das Objekt selbst.",
    ),
);

const IDENTIFICATION: MemberField = field(
    "identification",
    TEXT,
    &en_de("Identification", "Kennung"),
    &en_de(
        "The number or code identifying it; `null` where unstated.",
        "Die Nummer oder der Code, der es bezeichnet; `null` ohne Angabe.",
    ),
);

const NAME: MemberField = field(
    "name",
    TEXT,
    &en_de("Name", "Name"),
    &en_de(
        "Its name; `null` where unstated.",
        "Der Name; `null` ohne Angabe.",
    ),
);

const DESCRIPTION: MemberField = field(
    "description",
    TEXT,
    &en_de("Description", "Beschreibung"),
    &en_de(
        "Its description; `null` where unstated.",
        "Die Beschreibung; `null` ohne Angabe.",
    ),
);

const STATUS: MemberField = field(
    "status",
    TEXT,
    &en_de("Status", "Status"),
    &en_de(
        "Its status in the source's own term, such as `FINAL`; `null` where unstated.",
        "Der Status mit dem Begriff der Quelle, etwa `FINAL`; `null` ohne Angabe.",
    ),
);

pub(super) const APPROVALS: MemberDescriptor = MemberDescriptor {
    list: list(
        "approvals",
        &en_de("Approvals", "Genehmigungen"),
        &en_de(
            "The approvals the object or its type refers to, as the source states them. The \
             object's own come first; one both refer to is listed once, as the object's.",
            "Die Genehmigungen, auf die das Objekt oder sein Typ verweist, wie die Quelle sie \
             angibt. Die eigenen des Objekts stehen zuerst; eine, auf die beide verweisen, steht \
             einmal, als die des Objekts.",
        ),
    ),
    fields: &[
        field(
            "citation",
            TEXT,
            &en_de("As cited", "Wie zitiert"),
            &en_de(
                "Its identity in the source and its number or name, as findings name it.",
                "Die Identität in der Quelle und Nummer oder Name, wie Befunde sie nennen.",
            ),
        ),
        IDENTIFICATION,
        NAME,
        DESCRIPTION,
        STATUS,
        field(
            "level",
            TEXT,
            &en_de("Level", "Stufe"),
            &en_de(
                "The level it was given at; `null` where unstated.",
                "Die Stufe, auf der sie erteilt wurde; `null` ohne Angabe.",
            ),
        ),
        field(
            "qualifier",
            TEXT,
            &en_de("Qualifier", "Einschränkung"),
            &en_de(
                "What qualifies it, such as a condition; `null` where unstated.",
                "Was sie einschränkt, etwa eine Auflage; `null` ohne Angabe.",
            ),
        ),
        field(
            "approved_on",
            DATE,
            &en_de("Approved on", "Erteilt am"),
            &en_de(
                "The day it was given; `null` where unstated.",
                "Der Tag, an dem sie erteilt wurde; `null` ohne Angabe.",
            ),
        ),
        FROM_TYPE,
    ],
};

pub(super) const DOCUMENTS: MemberDescriptor = MemberDescriptor {
    list: list(
        "documents",
        &en_de("Documents", "Dokumente"),
        &en_de(
            "The documents the object or its type refers to, as the source states them, such as \
             a manual, a certificate or a test report. The object's own come first; one both \
             refer to is listed once, as the object's. No document is opened.",
            "Die Dokumente, auf die das Objekt oder sein Typ verweist, wie die Quelle sie \
             angibt, etwa eine Anleitung, ein Zertifikat oder ein Prüfbericht. Die eigenen des \
             Objekts stehen zuerst; eines, auf das beide verweisen, steht einmal, als das des \
             Objekts. Kein Dokument wird geöffnet.",
        ),
    ),
    fields: &[
        field(
            "citation",
            TEXT,
            &en_de("As cited", "Wie zitiert"),
            &en_de(
                "Its identity in the source and its number or name, as findings name it.",
                "Die Identität in der Quelle und Nummer oder Name, wie Befunde es nennen.",
            ),
        ),
        IDENTIFICATION,
        NAME,
        DESCRIPTION,
        field(
            "location",
            TEXT,
            &en_de("Location", "Ablageort"),
            &en_de(
                "Where it lies, such as a URI or a path; `null` where unstated.",
                "Wo es liegt, etwa eine URI oder ein Pfad; `null` ohne Angabe.",
            ),
        ),
        field(
            "revision",
            TEXT,
            &en_de("Revision", "Revision"),
            &en_de(
                "Its revision; `null` where unstated.",
                "Die Revision; `null` ohne Angabe.",
            ),
        ),
        field(
            "purpose",
            TEXT,
            &en_de("Purpose", "Zweck"),
            &en_de(
                "What it is for; `null` where unstated.",
                "Wozu es dient; `null` ohne Angabe.",
            ),
        ),
        field(
            "format",
            TEXT,
            &en_de("Format", "Format"),
            &en_de(
                "Its format, such as `application/pdf`; `null` where unstated.",
                "Das Format, etwa `application/pdf`; `null` ohne Angabe.",
            ),
        ),
        STATUS,
        field(
            "valid_from",
            DATE,
            &en_de("Valid from", "Gültig ab"),
            &en_de(
                "The first day it is valid; `null` where unstated.",
                "Der erste Tag, an dem es gilt; `null` ohne Angabe.",
            ),
        ),
        field(
            "valid_until",
            DATE,
            &en_de("Valid until", "Gültig bis"),
            &en_de(
                "The last day it is valid; `null` where unstated.",
                "Der letzte Tag, an dem es gilt; `null` ohne Angabe.",
            ),
        ),
        FROM_TYPE,
    ],
};
