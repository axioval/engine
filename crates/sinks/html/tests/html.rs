//! A report rendered through the default template and through custom ones.
//!
//! `tests/golden/report.html` is the whole default page of one report:
//! rewrite it with `AXIOVAL_BLESS=1 cargo test -p axioval-html`, for a
//! change meant to alter the page, and look at it in a browser.
#![allow(missing_docs)]

use std::path::Path;

use axioval_html::{
    DEFAULT_TEMPLATE, Input, InputRole, NotRun, Options, OutcomeList, Slot, Template,
    TemplateError, render,
};
use axioval_ir::causes::Cause;
use axioval_ir::contract::LocalizedText;
use axioval_ir::names::Names;
use axioval_ir::wording::Locale;
use axioval_ir::{
    DateTime, Evidence, ExternalId, Finding, Location, NotEvaluated, NotEvaluatedReason, Object,
    ObjectId, Place, Project, QuantityDimension, Report, ReportColumn, ReportTable, ReportValue,
    RuleId, RuleStatus, RuleSummary, Scope, Severity, SourceId, Superseded, SupersessionKind,
    SupersessionReason,
};

fn wall(n: u32) -> ObjectId {
    ObjectId::new(SourceId::new("ifc", "model.ifc").unwrap(), format!("#{n}")).unwrap()
}

fn project() -> Project {
    Project::new(vec![
        Object::new(wall(1), "IfcWall")
            .with_external_id(ExternalId::new("ifc-globalid", "0000000000000000000001").unwrap()),
        Object::new(wall(2), "IfcWall"),
    ])
    .unwrap()
}

/// A categorised, located finding whose message holds markup, an outcome
/// not evaluated, and a takeoff with an exact, a bounded and an unknown
/// value.
fn report() -> Report {
    let rule = RuleId::new("walls").unwrap();
    let mut finding = Finding::new(
        rule.clone(),
        wall(1),
        Severity::Error,
        "thinner than <script>alert(1)</script> & 0.2 m",
    )
    .with_related([wall(2)]);
    finding.categories = vec!["external".to_owned(), "load-bearing".to_owned()];
    finding.location = Some(Location {
        storeys: vec![Place {
            id: wall(9),
            name: Some("EG".to_owned()),
        }],
        ..Location::default()
    });
    let mut takeoff = ReportTable::grouped(
        rule.clone(),
        "takeoff",
        vec!["storey".to_owned()],
        vec![
            ReportColumn::number("count"),
            ReportColumn::quantity("sum_area", QuantityDimension::Area),
        ],
    )
    .unwrap();
    takeoff
        .push_group_row(
            Scope::Project,
            vec!["EG".to_owned()],
            vec![
                ReportValue::exact(2.0),
                ReportValue::measured(2.999_999, 3.000_001),
            ],
        )
        .unwrap();
    takeoff
        .push_group_row(
            Scope::Project,
            vec!["OG".to_owned()],
            vec![ReportValue::exact(1.0), ReportValue::Unknown],
        )
        .unwrap();
    Report {
        findings: vec![finding],
        not_evaluated: vec![NotEvaluated {
            explanation: None,
            wording: None,
            rule_id: RuleId::new("doors").unwrap(),
            scope: wall(2).into(),
            reason: NotEvaluatedReason::MissingService,
            message: "no geometry".to_owned(),
            location: None,
        }],
        tables: vec![takeoff],
        ..Report::default()
    }
}

fn options() -> Options {
    Options {
        external_id_scheme: Some("ifc-globalid".to_owned()),
        ..Options::new("2026-09-26T10:00:00Z")
    }
}

/// Where `needle` first appears in `html`.
fn at(html: &str, needle: &str) -> usize {
    html.find(needle)
        .unwrap_or_else(|| panic!("no {needle:?} in {html}"))
}

#[test]
fn the_default_template_renders_one_self_contained_file() {
    let html = render(&report(), &project(), &Template::default(), &options());
    assert!(html.starts_with("<!DOCTYPE html>"), "{html}");
    for id in [
        "id=\"cover\"",
        "id=\"summary\"",
        "id=\"rules\"",
        "id=\"categories\"",
        "id=\"findings\"",
        "id=\"not-evaluated\"",
        "id=\"stale-decisions\"",
        "id=\"tables\"",
    ] {
        at(&html, id);
    }
    // Sections in the default order.
    assert!(at(&html, "id=\"summary\"") < at(&html, "id=\"findings\""));
    assert!(at(&html, "id=\"findings\"") < at(&html, "id=\"tables\""));
    // Nothing is fetched or run: the style is inline, there is no script.
    for external in ["http://", "https://", "<script", "<link", " src="] {
        assert!(!html.contains(external), "{external}: {html}");
    }
    at(&html, "@page");
    // Report text is escaped.
    at(
        &html,
        "thinner than &lt;script&gt;alert(1)&lt;/script&gt; &amp; 0.2 m",
    );
    // The finding with its object, alias, category, location.
    at(
        &html,
        "<span class=\"kind\">IfcWall</span> <code>0000000000000000000001</code>",
    );
    at(&html, "external / load-bearing");
    at(&html, "Storey: EG");
    at(&html, "Not passed: 1 finding(s)");
    // The interval keeps both bounds; the unknown value says so.
    at(
        &html,
        "<td class=\"number bounded\">2.999999 – 3.000001</td>",
    );
    at(&html, "<td class=\"unknown\">not evaluated</td>");
    at(&html, "sum_area [m²]");
    // The outcome not evaluated, and its reason.
    at(&html, "missing service");
}

#[test]
fn the_same_report_renders_the_same_bytes() {
    let first = render(&report(), &project(), &Template::default(), &options());
    let second = render(&report(), &project(), &Template::default(), &options());
    assert_eq!(first, second);
}

#[test]
fn a_custom_template_reorders_and_leaves_out_sections() {
    let template = Template::parse(
        "<html><head><title>{{ title }}</title><style>{{style}}</style></head><body>\n\
         {{tables}}\n{{not-evaluated}}\n{{summary}}\n</body></html>\n",
    )
    .unwrap();
    assert_eq!(
        template.slots().collect::<Vec<_>>(),
        [
            Slot::Title,
            Slot::Style,
            Slot::Tables,
            Slot::NotEvaluated,
            Slot::Summary
        ]
    );
    let html = render(&report(), &project(), &template, &options());
    assert!(at(&html, "id=\"tables\"") < at(&html, "id=\"not-evaluated\""));
    assert!(at(&html, "id=\"not-evaluated\"") < at(&html, "id=\"summary\""));
    assert!(!html.contains("id=\"findings\""), "{html}");
    at(&html, "<title>Check report</title>");
}

#[test]
fn a_template_hiding_the_outcomes_not_evaluated_is_refused() {
    assert_eq!(
        Template::parse("{{summary}}"),
        Err(TemplateError::Missing(Slot::NotEvaluated))
    );
    assert_eq!(
        Template::parse("{{summary}}\n{{not-evaluated}}\n{{summary}}"),
        Err(TemplateError::Repeated {
            line: 3,
            slot: Slot::Summary
        })
    );
    assert!(matches!(
        Template::parse("{{summary}}{{not-evaluated}}\n{{ script }}"),
        Err(TemplateError::UnknownSlot { line: 2, .. })
    ));
    assert_eq!(
        Template::parse("{{summary\n}}"),
        Err(TemplateError::Unclosed { line: 1 })
    );
    // Inline values may repeat.
    Template::parse("{{title}} {{title}} {{summary}} {{not-evaluated}}").unwrap();
    // The built-in template places every slot.
    let default = Template::parse(DEFAULT_TEMPLATE).unwrap();
    assert_eq!(default.slots().count(), Slot::ALL.len() - 1);
}

#[test]
fn a_clean_run_says_it_passed_and_a_decision_is_shown() {
    let mut report = report();
    report.not_evaluated.clear();
    let html = render(
        &Report::default(),
        &project(),
        &Template::default(),
        &options(),
    );
    at(
        &html,
        "Passed: everything was evaluated and nothing was found",
    );
    let decided = &mut report.findings[0];
    decided.decision = Some(axioval_ir::FindingDecision {
        status: axioval_ir::DecisionStatus::Accepted,
        author: "reviewer".to_owned(),
        date: "2026-09-27T08:00:00Z".parse::<DateTime>().unwrap(),
        comments: Vec::new(),
        assigned_to: Some("structure".to_owned()),
        due_date: None,
        priority: None,
        labels: Vec::new(),
        evidence: axioval_ir::EvidenceCheck::Changed,
        changes: Vec::new(),
    });
    let html = render(&report, &project(), &Template::default(), &options());
    at(&html, "<strong>accepted</strong> by reviewer");
    at(&html, "changed since the decision");
    at(&html, "assigned to structure");
}

#[test]
fn an_expression_rules_finding_shows_its_deciding_path() {
    let step = |path: &str, kind: &str, label: Option<&str>, value: &str, deciding: bool| {
        axioval_ir::ExplanationEntry {
            members: None,
            wording: None,
            path: path.to_owned(),
            kind: kind.to_owned(),
            label: label.map(Into::into),
            value: Some(value.to_owned()),
            not_evaluated: None,
            deciding,
        }
    };
    let mut report = report();
    let mut finding = Finding::new(
        RuleId::new("cover").unwrap(),
        wall(3),
        Severity::Error,
        "requirement does not hold",
    );
    finding.explanation = Some(axioval_ir::Explanation {
        entries: vec![
            step("requirement.and[0]", "isDefined", None, "true", false),
            step(
                "requirement.and[1].compare.left",
                "property",
                Some("cover"),
                "0.035 m",
                true,
            ),
            step("requirement.and[1]", "compare", None, "false", true),
            step("requirement", "and", None, "false", true),
        ],
        truncated: false,
    });
    report.findings.push(finding);
    let html = render(&report, &project(), &Template::default(), &options());
    assert!(
        html.contains(
            "<ol class=\"why\"><li>cover (requirement.and[1].compare.left) = 0.035 m</li>\
             <li>requirement.and[1] (compare) = false</li>\
             <li>requirement (and) = false</li></ol>"
        ),
        "{html}"
    );
    assert!(
        !html.contains("isDefined"),
        "only the deciding path is shown"
    );
}

/// A report with something in every section: evidence of two sources, a
/// decision, a stale one, a superseded object and rule statuses, over the
/// inputs a host states.
fn full() -> (Report, Options) {
    let mut report = report();
    let other = SourceId::new("ifc", "structure.ifc").unwrap();
    let finding = &mut report.findings[0];
    finding.evidence = vec![
        Evidence::exact(wall(1).source, "#1.Width"),
        Evidence::new(other.clone(), "#77/body", false),
    ];
    finding.decision = Some(decided());
    report.findings.push(Finding::new(
        RuleId::new("cover").unwrap(),
        Scope::Source(other.clone()),
        Severity::Warning,
        "states no exposure class",
    ));
    let summary = |rule: &str, checked, failed, not_evaluated, status| RuleSummary {
        rule_id: RuleId::new(rule).unwrap(),
        checked,
        failed,
        not_evaluated,
        status,
        timing: None,
    };
    report.rules = vec![
        summary("cover", 4, 0, 0, RuleStatus::Failed),
        summary("doors", 1, 0, 1, RuleStatus::NotEvaluated),
        summary("slabs", 12, 0, 0, RuleStatus::Passed),
        summary("stairs", 0, 0, 0, RuleStatus::NothingSelected),
        summary("walls", 2, 1, 0, RuleStatus::Failed),
    ];
    report.superseded = vec![Superseded {
        object: ObjectId::new(other, "#5").unwrap(),
        by: wall(1),
        reason: SupersessionReason::new(SupersessionKind::ById, "same id and body"),
    }];
    let options = Options {
        locale: axioval_ir::wording::Locale::En,
        title: "Ground floor".to_owned(),
        inputs: vec![
            Input {
                role: InputRole::Ruleset,
                name: "example.walls".to_owned(),
                version: Some("1.2.0".to_owned()),
                digest: None,
            },
            Input {
                role: InputRole::Terrain,
                name: "site.xml".to_owned(),
                version: None,
                digest: Some(format!("sha256:{}", "0a".repeat(32))),
            },
        ],
        not_run: vec![NotRun {
            name: "3. Long names".to_owned(),
            reasons: vec!["applicability: not supported".to_owned()],
        }],
        ..options()
    };
    (report, options)
}

fn decided() -> axioval_ir::FindingDecision {
    axioval_ir::FindingDecision {
        status: axioval_ir::DecisionStatus::Rejected,
        author: "reviewer".to_owned(),
        date: "2026-09-27T08:00:00Z".parse::<DateTime>().unwrap(),
        comments: Vec::new(),
        assigned_to: Some("structure".to_owned()),
        due_date: None,
        priority: None,
        labels: Vec::new(),
        evidence: axioval_ir::EvidenceCheck::Unchanged,
        changes: Vec::new(),
    }
}

#[test]
fn the_default_template_renders_the_golden_page() {
    let (report, options) = full();
    let html = render(&report, &project(), &Template::default(), &options);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/report.html");
    if std::env::var_os("AXIOVAL_BLESS").is_some_and(|value| value == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &html).unwrap();
    }
    let golden = std::fs::read_to_string(&path).unwrap();
    assert!(
        html == golden,
        "the page differs from tests/golden/report.html; see the file's header: {html}"
    );
}

#[test]
fn a_finding_shows_its_evidence_and_a_superseded_object_its_replacement() {
    let (report, options) = full();
    let html = render(&report, &project(), &Template::default(), &options);
    // The subject's own source is not repeated; another one is named.
    at(
        &html,
        "Evidence:<br><code>#1.Width</code> (exact)<br><code>ifc:structure.ifc</code> <code>#77/body</code> (not exact)",
    );
    at(&html, "Superseded objects");
    at(&html, "same id and body");
    // The inputs, with the digest the host states.
    at(&html, "<code>example.walls</code> version 1.2.0");
    at(&html, &format!("sha256:{}", "0a".repeat(32)));
}

#[test]
fn what_was_not_evaluated_is_counted_wherever_the_status_is() {
    // Beside findings, on the cover and in the summary.
    let html = render(&report(), &project(), &Template::default(), &options());
    let status = "Not passed: 1 finding(s), and 1 outcome(s) not evaluated";
    assert_eq!(html.matches(status).count(), 2, "{html}");

    // A part of the check that did not run: never a pass, though the
    // report itself is clean.
    let options = Options {
        locale: axioval_ir::wording::Locale::En,
        not_run: full().1.not_run,
        ..options()
    };
    let html = render(
        &Report::default(),
        &project(),
        &Template::default(),
        &options,
    );
    at(
        &html,
        "Incomplete: nothing found, but 1 part(s) of the check not run",
    );
    at(
        &html,
        "<td>3. Long names</td><td>applicability: not supported</td>",
    );
    assert!(!html.contains("Passed:"), "{html}");
    assert!(!html.contains("Every outcome was evaluated"), "{html}");

    // Rules that checked nothing are named under a pass.
    let mut vacuous = full().0;
    vacuous.findings.clear();
    vacuous.not_evaluated.clear();
    let html = render(
        &vacuous,
        &project(),
        &Template::default(),
        &Options::new(""),
    );
    at(&html, "Passed:");
    at(&html, "1 rule(s) selected no object.");
    // Without recorded statuses, the page says what it cannot say.
    let html = render(
        &Report::default(),
        &project(),
        &Template::default(),
        &Options::new(""),
    );
    at(&html, "This run recorded no rule statuses");
}

/// Every text a model, package, reviewer or host states, hostile.
#[test]
#[allow(clippy::too_many_lines)] // One field after another.
fn hostile_text_stays_text_everywhere() {
    const EVIL: &str =
        "\"'><script>alert(1)</script></style><img src=x onerror=y>{{tables}}\u{0}\u{202e}&amp;";
    let evil = || EVIL.to_owned();
    let source = || SourceId::new("ifc", EVIL).unwrap();
    let id = || ObjectId::new(source(), EVIL).unwrap();
    let rule = RuleId::new("evil").unwrap();
    let project = Project::new(vec![
        Object::new(id(), EVIL).with_external_id(ExternalId::new("ifc-globalid", EVIL).unwrap()),
    ])
    .unwrap();
    let place = || Place {
        id: id(),
        name: Some(evil()),
    };
    let location = Location {
        storeys: vec![place()],
        spaces: vec![Place {
            id: id(),
            name: None,
        }],
        unresolved: Some(evil()),
    };
    let mut decision = decided();
    decision.author = evil();
    decision.assigned_to = Some(evil());
    decision.priority = Some(evil());
    decision.labels = vec![evil()];
    let mut finding = Finding::new(rule.clone(), id(), Severity::Error, EVIL).with_related([id()]);
    finding.categories = vec![evil()];
    finding.evidence = vec![Evidence::exact(wall(1).source, EVIL)];
    finding.location = Some(location.clone());
    finding.decision = Some(decision);
    let explanation = axioval_ir::Explanation {
        entries: vec![axioval_ir::ExplanationEntry {
            members: None,
            wording: None,
            path: evil(),
            kind: evil(),
            label: Some(evil().into()),
            value: Some(evil()),
            not_evaluated: None,
            deciding: true,
        }],
        truncated: false,
    };
    finding.explanation = Some(explanation.clone());
    // The contract refuses such names of a table and its columns.
    let mut table = ReportTable::grouped(
        rule.clone(),
        "takeoff",
        vec!["group".to_owned()],
        vec![ReportColumn::text("text")],
    )
    .unwrap();
    table
        .push_group_row(
            Scope::Project,
            vec![evil()],
            vec![ReportValue::Text { value: evil() }],
        )
        .unwrap();
    let report = Report {
        findings: vec![finding],
        not_evaluated: vec![NotEvaluated {
            rule_id: rule,
            scope: id().into(),
            reason: NotEvaluatedReason::InvalidEvidence,
            message: evil(),
            location: Some(location),
            explanation: Some(explanation),
            wording: None,
        }],
        tables: vec![table],
        superseded: vec![Superseded {
            object: id(),
            by: id(),
            reason: SupersessionReason::new(SupersessionKind::Declared, EVIL),
        }],
        ..Report::default()
    };
    let options = Options {
        locale: axioval_ir::wording::Locale::En,
        title: evil(),
        date: evil(),
        external_id_scheme: Some("ifc-globalid".to_owned()),
        names: Names {
            rules: [("evil".to_owned(), LocalizedText::plain(EVIL))].into(),
            objects: [(id(), evil())].into(),
            ..Names::default()
        },
        causes: vec![Cause {
            text: evil(),
            code: None,
            outcomes: 1,
            objects: 1,
            rules: ["evil".to_owned()].into(),
            model_data: 1,
            first: 0,
            members: vec![0],
        }],
        cited: 20,
        not_evaluated: OutcomeList::Folded,
        inputs: vec![Input {
            role: InputRole::Zones,
            name: evil(),
            version: Some(evil()),
            digest: Some(evil()),
        }],
        not_run: vec![NotRun {
            name: evil(),
            reasons: vec![evil()],
        }],
    };
    let html = render(&report, &project, &Template::default(), &options);
    for live in ["<script", "<img", "\"'>", "\u{0}", "&amp;lt;"] {
        assert!(!html.contains(live), "{live:?}: {html}");
    }
    // One style element, closed once; a placeholder in a text is a text.
    assert_eq!(html.matches("</style>").count(), 1);
    assert_eq!(html.matches("id=\"tables\"").count(), 1);
    at(&html, "{{tables}}\u{fffd}");
    // Every tag is one the sink or the template writes.
    let known = [
        "!DOCTYPE", "a", "bdi", "body", "br", "code", "dd", "details", "div", "dl", "dt", "em",
        "h1", "h2", "h3", "head", "header", "html", "li", "main", "meta", "ol", "p", "section",
        "span", "strong", "style", "summary", "table", "tbody", "td", "th", "thead", "title", "tr",
    ];
    for tag in html.split('<').skip(1) {
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '!')
            .collect();
        assert!(known.contains(&name.as_str()), "<{name}: {html}");
    }
}

#[test]
fn rules_whose_ids_differ_only_in_punctuation_keep_their_own_anchors() {
    let mut report = Report::default();
    for rule in ["pack/a.b", "pack/a-b", "pack/a_b"] {
        report.findings.push(Finding::new(
            RuleId::new(rule).unwrap(),
            wall(1),
            Severity::Info,
            "x",
        ));
    }
    let html = render(&report, &project(), &Template::default(), &options());
    let ids: Vec<&str> = html
        .split("id=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    let unique: std::collections::BTreeSet<&&str> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "{ids:?}");
}

/// A template states its own title and logo as literal markup.
#[test]
fn a_template_states_its_own_title_and_logo() {
    let template = Template::parse(
        "<title>Office</title><style>{{style}}</style>\n\
         <p class=\"logo\">Example Office</p>\n{{cover}}{{not-evaluated}}{{summary}}",
    )
    .unwrap();
    let html = render(&report(), &project(), &template, &options());
    assert!(at(&html, "Example Office") < at(&html, "id=\"cover\""));
}

/// 30,000 outcomes: the page grows with the report and no faster.
#[test]
fn a_large_report_renders_in_linear_size() {
    let render_of = |count: u32| {
        let mut large = Report::default();
        for n in 0..count / 2 {
            let rule = RuleId::new(format!("rule-{}", n % 40)).unwrap();
            let mut finding = Finding::new(
                rule.clone(),
                wall(1_000_000 + n),
                Severity::Warning,
                "the clear width is less than 0.9 m",
            );
            finding.evidence = vec![Evidence::exact(wall(1).source, format!("#{n}"))];
            large.findings.push(finding);
            large.not_evaluated.push(NotEvaluated {
                rule_id: rule,
                scope: wall(1_000_000 + n).into(),
                reason: NotEvaluatedReason::IncompleteEvidence,
                message: "the source states no width".to_owned(),
                location: None,
                explanation: None,
                wording: None,
            });
        }
        let project = Project::new(
            (0..count / 2)
                .map(|n| Object::new(wall(1_000_000 + n), "IfcDoor"))
                .collect(),
        )
        .unwrap();
        let start = std::time::Instant::now();
        let html = render(&large, &project, &Template::default(), &options());
        println!(
            "{count} outcomes: {} bytes, {:?}",
            html.len(),
            start.elapsed()
        );
        assert_eq!(html.matches("<tr><td>").count(), count as usize + 41);
        html.len()
    };
    let (small, large) = (render_of(3_000), render_of(30_000));
    assert!(large < small * 11, "{small} then {large}");
}

/// The rule `walls` named in English and German, `doors` without a language,
/// and two walls, one like a tag and one like a word of the catalogues.
fn names() -> Names {
    let walls = LocalizedText {
        default: "Walls & <b>linings</b>".to_owned(),
        translations: [("de".to_owned(), "Wände & <b>Zargen</b>".to_owned())].into(),
    };
    Names {
        rules: [
            ("walls".to_owned(), walls),
            ("doors".to_owned(), LocalizedText::plain("Door sizes")),
        ]
        .into(),
        objects: [
            (wall(1), "<i>W-12</i>".to_owned()),
            (wall(2), "door".to_owned()),
        ]
        .into(),
        ..Names::default()
    }
}

#[test]
fn rules_and_objects_are_called_by_their_names_beside_their_ids() {
    let page = |locale| {
        let options = Options {
            names: names(),
            locale,
            ..options()
        };
        render(&report(), &project(), &Template::default(), &options)
    };
    for (locale, rule, walls) in [
        (Locale::En, "Rule", "Walls &amp; &lt;b&gt;linings&lt;/b&gt;"),
        (Locale::De, "Regel", "Wände &amp; &lt;b&gt;Zargen&lt;/b&gt;"),
    ] {
        let html = page(locale);
        at(
            &html,
            &format!(
                "<h3 id=\"findings:walls\">{rule} <bdi class=\"name\">{walls}</bdi> <code class=\"muted\">walls</code></h3>"
            ),
        );
        // The rules and the categories.
        let cell = format!(
            "<tr><td><bdi class=\"name\">{walls}</bdi><br><code class=\"muted\">walls</code></td>"
        );
        assert_eq!(html.matches(&cell).count(), 2, "{html}");
        at(
            &html,
            &format!(
                "<bdi class=\"name\">{walls}</bdi> <code class=\"muted\">walls</code> · takeoff</h3>"
            ),
        );
        // A name without the language is shown as it is stated.
        at(&html, "<bdi class=\"name\">Door sizes</bdi>");
        at(
            &html,
            "<span class=\"kind\">IfcWall</span> <bdi class=\"name\">&lt;i&gt;W-12&lt;/i&gt;</bdi> <code>0000000000000000000001</code><br><code class=\"muted\">ifc:model.ifc/#1</code>",
        );
        // An object's name is never translated: once related, once open.
        assert_eq!(
            html.matches("<bdi class=\"name\">door</bdi>").count(),
            2,
            "{html}"
        );
        assert!(!html.contains("<b>") && !html.contains("<i>"), "{html}");
    }
}

/// Three outcomes of two rules: two walls apart from the first model, and
/// one without a service.
fn open_report() -> Report {
    let open = |rule: &str, n, message: &str| NotEvaluated {
        explanation: None,
        wording: None,
        rule_id: RuleId::new(rule).unwrap(),
        scope: wall(n).into(),
        reason: NotEvaluatedReason::IncompleteEvidence,
        message: message.to_owned(),
        location: None,
    };
    Report {
        not_evaluated: vec![
            open("doors", 1, "no <service>"),
            open("walls", 1, "ifc:model.ifc/#1 lies 18.85 m away"),
            open("doors", 2, "ifc:model.ifc/#2 lies 7 m away"),
        ],
        ..Report::default()
    }
}

#[test]
fn what_was_not_evaluated_is_summed_up_by_cause_ahead_of_its_list() {
    let page = |options| render(&open_report(), &project(), &Template::default(), &options);
    let html = page(options());
    let row = |text: &str, outcomes: usize, objects: usize, rules: &str| {
        format!(
            "<tr><td>{text}</td><td class=\"number\">{outcomes}</td><td class=\"number\">{objects}</td><td>{rules}</td></tr>"
        )
    };
    // The most frequent first, all of them ahead of the list.
    let first = at(
        &html,
        &row(
            "… lies … m away",
            2,
            2,
            "<code>doors</code>, <code>walls</code>",
        ),
    );
    let second = at(
        &html,
        &row("no &lt;service&gt;", 1, 1, "<code>doors</code>"),
    );
    assert!(first < second && second < at(&html, "<h3 id=\"not-evaluated:doors\">"));
    assert!(!html.contains("Model data"), "{html}");
    // The causes of the host, told in its words, where they miss nothing.
    let cause = |outcomes| Cause {
        text: "fernab & lose".to_owned(),
        code: Some("apart".to_owned()),
        outcomes,
        objects: 2,
        rules: ["walls".to_owned()].into(),
        model_data: outcomes,
        first: 1,
        members: (1..=outcomes).collect(),
    };
    let german = Options {
        causes: vec![cause(3)],
        names: names(),
        locale: Locale::De,
        ..options()
    };
    let html = page(german.clone());
    at(&html, "<h3>Nach Ursache</h3>");
    at(
        &html,
        "<th scope=\"col\" class=\"col-reason\">Modelldaten</th>",
    );
    at(
        &html,
        "<tr><td>fernab &amp; lose</td><td class=\"number\">3</td><td class=\"number\">2</td><td><bdi class=\"name\">Wände &amp; &lt;b&gt;Zargen&lt;/b&gt;</bdi> <code class=\"muted\">walls</code></td><td>ja</td></tr>",
    );
    let html = page(Options {
        causes: vec![cause(2)],
        ..german
    });
    assert!(!html.contains("fernab"), "{html}");
    // Nothing is summed up where nothing was left open.
    let html = render(
        &Report::default(),
        &project(),
        &Template::default(),
        &options(),
    );
    assert!(!html.contains("By cause"), "{html}");
}

#[test]
fn the_list_of_outcomes_is_folded_or_left_out_only_when_asked() {
    let page = |not_evaluated| {
        let options = Options {
            not_evaluated,
            ..options()
        };
        render(&open_report(), &project(), &Template::default(), &options)
    };
    let full = page(OutcomeList::Full);
    assert_eq!(full, page(OutcomeList::default()));
    assert!(!full.contains("<details"), "{full}");
    let folded = page(OutcomeList::Folded);
    // The same list, closed.
    assert_eq!(
        folded
            .replace(
                "<details>\n<summary>All 3 outcome(s) by rule</summary>\n",
                ""
            )
            .replace("</details>\n", ""),
        full
    );
    let left_out = page(OutcomeList::LeftOut);
    assert!(!left_out.contains("not-evaluated:doors"), "{left_out}");
    at(
        &left_out,
        "The list of the 3 outcome(s) not evaluated is left out of this report.",
    );
    // The causes and every count stay.
    for page in [&full, &folded, &left_out] {
        at(page, "<td>… lies … m away</td>");
        at(page, "Incomplete: nothing found, but 3");
    }
}

/// A value `shared` walls state: a finding for each of the last few walls,
/// citing all the others and a piece of evidence for every one.
fn repeated(shared: u32) -> (Report, Project) {
    let evidence: Vec<Evidence> = (1..=shared)
        .map(|n| {
            let locator = format!("ifc:sha256:ab:attribute:#{n}:Name");
            let mut evidence = Evidence::exact(wall(n).source, locator);
            evidence.exact = n != 30;
            evidence
        })
        .collect();
    let findings = (shared - 7..=shared)
        .map(|n| {
            let mut finding = Finding::new(
                RuleId::new("unique").unwrap(),
                wall(n),
                Severity::Error,
                "`Same` is also used by others",
            )
            .with_related((1..=shared).filter(|other| *other != n).map(wall));
            finding.evidence.clone_from(&evidence);
            finding
        })
        .collect();
    let project = Project::new(
        (1..=shared)
            .map(|n| Object::new(wall(n), "IfcWall"))
            .collect(),
    )
    .unwrap();
    (
        Report {
            findings,
            ..Report::default()
        },
        project,
    )
}

#[test]
fn a_finding_lists_the_first_objects_and_evidence_it_cites_and_counts_the_rest() {
    let page = |shared, options: &Options| {
        let (report, project) = repeated(shared);
        render(&report, &project, &Template::default(), options)
    };
    let html = page(3_000, &options());
    let first = &html[at(&html, "<tr><td>1</td>")..];
    let first = &first[..at(first, "</tr>")];
    // Itself and 20 others.
    assert_eq!(first.matches("class=\"kind\"").count(), 21, "{first}");
    at(first, "</code><br>and 2979 more</p>");
    // The evidence of the subject itself is among what is listed.
    assert_eq!(first.matches("ifc:sha256:ab:").count(), 20, "{first}");
    at(
        first,
        ":#2993:Name</code> (exact)<br>and 2980 more, 1 of them not exact</p>",
    );
    assert!(!first.contains("#30:"), "{first}");
    // Ten times the objects make the ids longer and nothing else.
    let few = page(300, &options());
    assert!(
        html.len() < few.len() + 1_000,
        "{} {}",
        few.len(),
        html.len()
    );
    let german = page(
        300,
        &Options {
            cited: 2,
            locale: Locale::De,
            ..options()
        },
    );
    at(&german, "<br>und 297 weitere</p>");
    at(&german, "<br>und 298 weitere, davon 1 nicht exakt</p>");
    // As many as the limit are listed as they always were.
    let (report, project) = repeated(20);
    let all = render(&report, &project, &Template::default(), &options());
    assert!(!all.contains(" more"), "{all}");
}
