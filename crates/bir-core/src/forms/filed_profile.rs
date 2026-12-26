//! What a filed return of BIR's program says of its filer. `loadBGData` puts
//! the texts of the tax profile into the page's boxes, and each form names
//! those boxes in its own way.

use std::collections::BTreeMap;

use super::profile_lines::{one_address, one_name};

/// The filer's texts, each empty where the return has no box for it or nothing
/// in it.
#[derive(Default)]
pub(crate) struct FiledProfile {
    pub name: String,
    pub address: String,
    pub rdo_code: String,
    pub zip_code: String,
    pub phone: String,
    pub email: String,
    pub line_of_business: String,
}

/// Boxes of one text: the first, then the later ones it goes on in.
type Boxes = (&'static str, &'static [&'static str]);

/// A sale names two parties; the filer is the one the page fills.
const FILER_OF_A_SALE: &[(&str, &str, &str)] = &[
    ("1606", "txtBuyerName", "txtBuyerAddress"),
    ("1706", "txtSellerName", "txtSellerAddress"),
];

const NAME: &[Boxes] = &[
    ("txtTaxpayerName", &[]),
    ("taxpayerName", &[]),
    ("registeredName", &[]),
    ("registeredName_1", &[]),
    ("txtTaxpayerName1", &[]),
    ("txtTPName", &[]),
    ("txtWthhldngAgntsNme", &[]),
    ("txtDonorName", &[]),
    ("txtTaxpayerNo8a", &[]),
    ("ProfileName", &[]),
    ("txtI8RegisteredName", &[]),
    ("txtPg1I7TaxpayerName", &[]),
    ("txtPg1I8TaxpayerName", &[]),
    ("txtPg1Pt1I6Name", &[]),
    ("txtPg1Pt1I6RegisteredName", &[]),
    ("txtPg1Pt1I7RegisteredName", &[]),
    ("txtPg1Pt1I7WithholdingAgentsName", &[]),
    (
        "txtPg1Pt1I8RegisteredName",
        &["txtPg1Pt1I8RegisteredName2", "txtPg1Pt1I8RegisteredName3"],
    ),
    (
        "txtPg1Pt1I8Name1",
        &["txtPg1Pt1I8Name2", "txtPg1Pt1I8Name3"],
    ),
    (
        "txtPg1Pt1I9RegisteredName",
        &["txtPg1Pt1I9RegisteredName2", "txtPg1Pt1I9RegisteredName3"],
    ),
];

const ADDRESS: &[Boxes] = &[
    ("txtAddress", &["txtAddress2"]),
    ("registeredAddress", &[]),
    ("registeredAddress_1", &[]),
    ("taxpayerAddress", &[]),
    ("txtRegAddress", &["txtRegAddress2"]),
    ("ProfileAddress1", &["ProfileAddress2"]),
    ("txtI9RegisteredAddress", &[]),
    ("txtPg1I8Address", &["txtPg1I8Address2"]),
    ("txtPg1I9Address", &["txtPg1I9Address2"]),
    (
        "txtPg1Pt1I7RegisteredAddress",
        &["txtPg1Pt1I7RegisteredAddress2"],
    ),
    (
        "txtPg1Pt1I8RegisteredAddress",
        &["txtPg1Pt1I8RegisteredAddress2"],
    ),
    (
        "txtPg1Pt1I9RegisteredAddress",
        &[
            "txtPg1Pt1I9RegisteredAddress2",
            "txtPg1Pt1I9RegisteredAddress3",
        ],
    ),
    (
        "txtPg1Pt1I10RegisteredAddress",
        &[
            "txtPg1Pt1I10RegisteredAddress2",
            "txtPg1Pt1I10RegisteredAddress3",
        ],
    ),
    (
        "txtPg1Pt1I9Address1",
        &["txtPg1Pt1I9Address2", "txtPg1Pt1I9Address3"],
    ),
];

const RDO_CODE: &[&str] = &[
    "txtRDOCode",
    "rdoCode",
    "txtRDOCode_1",
    "txtRDOCodea",
    "txtRDO",
    "hdnRDO",
    "txtPg1I5RDOCode",
    "txtPg1I5RDO",
    "txtPg1I6RDO",
    "hdnPg1Pt1I7RDO",
    "txtPg1Pt1I7RDO",
    "rdoPg1Pt1I5RDO",
];

const ZIP_CODE: &[&str] = &[
    "txtZipCode",
    "zipCode",
    "taxpayerZip",
    "txtZIP",
    "ProfileZipCode",
    "txtI10ZipCode",
    "txtPg1I8AZipCode",
    "txtPg1I9AZipCode",
    "txPg1I7ZipCode",
    "txPg1I8ZipCode",
    "txPg1I9ZipCode",
];

const PHONE: &[&str] = &[
    "txtTelNum",
    "telephoneNumber",
    "phoneNumber",
    "telNo",
    "txtTelno",
    "txtTelephoneNum",
    "txtContact",
    "txtTelNum10a",
    "taxpayerContactNumber",
    "ProfileContactNum",
    "txtI7TelNo",
    "txtPg1I14TelNum",
    "txtPg1I15TelNum",
    "txtPg1Pt1I8ContactNumber",
    "txtPg1Pt1I9ContactNumber",
    "txtPg1Pt1I11ContactNumber",
    "txtPg1Pt1I11Contact",
];

const EMAIL: &[&str] = &[
    "txtEmail",
    "txtEmaila",
    "taxpayerEmailAddress",
    "ProfileEmailAddr",
    "txtI11Email",
    "txtPg1I10Email",
    "txtPg1Pt1I9Email",
    "txtPg1Pt1I10Email",
    "txtPg1Pt1I11Email",
    "txtPg1Pt1I12Email",
];

const LINE_OF_BUSINESS: &[&str] = &["txtLineBus", "txtLOB", "txtLineOfBusiness"];

/// The filer's texts in a file of BIR's program. `identity` is the form as the
/// file's name has it (`1601Cv2018`); `fields` are the file's values, decoded.
pub(crate) fn filed_profile(identity: &str, fields: &BTreeMap<String, String>) -> FiledProfile {
    let code = identity.split_once('v').map_or(identity, |(code, _)| code);
    let of_file = |name: &str| {
        fields
            .iter()
            .find(|(key, value)| {
                let field = key.rsplit(':').next();
                field.is_some_and(|field| field.eq_ignore_ascii_case(name))
                    && !value.trim().is_empty()
            })
            .map(|(_, value)| value.as_str())
    };
    let one = |names: &[&str]| {
        (names.iter().find_map(|name| of_file(name)))
            .unwrap_or_default()
            .to_string()
    };
    let over = |boxes: &[Boxes], join: fn(&str, &str, &[&str]) -> String| {
        (boxes.iter())
            .find_map(|(first, later)| Some((of_file(first)?, later)))
            .map(|(first, later)| {
                let later: Vec<&str> = later.iter().filter_map(|name| of_file(name)).collect();
                join(code, first, &later)
            })
            .unwrap_or_default()
    };
    let (name, address) = match FILER_OF_A_SALE.iter().find(|(form, ..)| *form == code) {
        Some((_, name, address)) => (one(&[name]), one(&[address])),
        None => (over(NAME, one_name), over(ADDRESS, one_address)),
    };
    // On other forms a box of this name describes something else.
    let line_of_business = match code {
        "2553" => one(&["txtDescription"]),
        _ => one(LINE_OF_BUSINESS),
    };
    FiledProfile {
        name,
        address,
        rdo_code: one(RDO_CODE),
        zip_code: one(ZIP_CODE),
        phone: one(PHONE),
        email: one(EMAIL),
        line_of_business,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// A file's values as the import reads them.
    fn as_read(boxes: impl IntoIterator<Item = (String, String)>) -> BTreeMap<String, String> {
        (boxes.into_iter())
            .map(|(key, value)| {
                let read = crate::bir_xml::decode_bir_value(&value).unwrap_or(value);
                (key, read)
            })
            .collect()
    }

    /// The returns recorded from BIR's own program, one or more per form: each
    /// gives the profile every text it holds.
    #[test]
    fn every_recorded_return_gives_the_texts_of_its_filer() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sample-payloads");
        let mut absent: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        let (mut forms, mut faults) = (BTreeSet::new(), Vec::new());
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let file = path.file_name().unwrap().to_str().unwrap().to_string();
            let Some(name) = file.strip_suffix(".official.xml") else {
                continue;
            };
            let code = name.split_once('-').unwrap().0;
            let content = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
            let fields = as_read(
                crate::bir_xml::parse_bir_xml_encoded_occurrences_checked(&content)
                    .unwrap()
                    .into_iter()
                    .map(|field| (field.field_id, field.encoded_value)),
            );
            forms.insert(code.to_string());
            let read = filed_profile(&format!("{code}v2018"), &fields);
            for (fact, text, wanted) in [
                ("name", &read.name, "DUMMY"),
                ("address", &read.address, "SAMPLE"),
                ("rdo code", &read.rdo_code, "039"),
                ("zip code", &read.zip_code, "1100"),
                ("phone", &read.phone, "09170000000"),
                ("email", &read.email, "SAMPLE.TAXPAYER@EXAMPLE.COM"),
                (
                    "line of business",
                    &read.line_of_business,
                    "SAMPLE CONSULTING SERVICES",
                ),
            ] {
                if text.is_empty() {
                    absent.entry(fact).or_default().insert(code.to_string());
                } else if !text.to_uppercase().contains(wanted) {
                    faults.push(format!("{file} {fact}: {text:?}"));
                }
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
        assert_eq!(forms.len(), 43, "{forms:?}");
        // The rest of the forms hold the text in every return.
        let absent: Vec<(&str, String)> = (absent.into_iter())
            .map(|(fact, forms)| (fact, forms.into_iter().collect::<Vec<_>>().join(" ")))
            .collect();
        assert_eq!(
            absent,
            [
                ("address", "1701MS"),
                // Not every recorded return of 1707A has its box filled.
                ("email", "1707A"),
                (
                    "line of business",
                    "1600WP 1602Q 1604C 1606 1701MS 1702MX 1702RT 1706 1801 2200A 2200AN 2200T 2550Q 2551Q"
                ),
                ("phone", "1600WP 1606 1706"),
                ("zip code", "1606 1701MS 1706 1801"),
            ]
            .map(|(fact, forms)| (fact, forms.to_string()))
        );
    }

    /// The files of BIR's own pages (jsdom) for names up to 230 letters and
    /// addresses up to 300, on every form: over all their boxes, the cut inside
    /// `%20` too.
    #[test]
    fn a_long_name_and_address_are_read_from_every_box() {
        let bir: serde_json::Value = serde_json::from_str(include_str!(
            "../../../bir-app-api/src/screen_form_module/tests/fixtures/long_profile.jsdom.json"
        ))
        .unwrap();
        let (mut names, mut addresses, mut split) = (0, 0, BTreeSet::new());
        let mut broken = 0;
        for (form, cases) in bir["forms"].as_object().unwrap() {
            let code = form.split_once("-v").unwrap().0.to_uppercase();
            for (case, boxes) in cases.as_object().unwrap() {
                let boxes: BTreeMap<String, String> =
                    serde_json::from_value(boxes.clone()).unwrap();
                let of_case = |fact: &str| bir["cases"][case][fact].as_str().unwrap();
                broken += usize::from(
                    (boxes.values()).any(|text| text.ends_with('%') || text.ends_with("%2")),
                );
                if (boxes.iter()).any(|(key, text)| key.contains("Address2") && !text.is_empty()) {
                    split.insert(code.clone());
                }
                let read = filed_profile(&format!("{code}v2018"), &as_read(boxes));
                // The fixture holds the boxes that differ from a short name and address.
                if case == "long" || !read.name.is_empty() {
                    assert_eq!(read.name, of_case("name"), "{code} {case}");
                    names += 1;
                }
                if (case == "long" && code != "1701MS") || !read.address.is_empty() {
                    let most = if [
                        "1600PT", "1600VT", "1707", "2200C", "2200M", "2200P", "2552",
                    ]
                    .contains(&code.as_str())
                    {
                        160
                    } else {
                        300
                    };
                    let filed: String = of_case("address").chars().take(most).collect();
                    assert_eq!(read.address, filed, "{code} {case}");
                    addresses += 1;
                }
            }
        }
        assert_eq!(split.len(), 23, "{split:?}");
        assert!(
            names > 200 && addresses > 600 && broken > 20,
            "{names} {addresses} {broken}"
        );
    }
}
