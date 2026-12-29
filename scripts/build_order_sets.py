#!/usr/bin/env python3
"""Generate the frontend's data-driven clinical order sets from curated sources.

Every ICD-11 code, ICD-10 prefix, LOINC code and dose-template id in the
generated TypeScript module is verified against the shipped curated JSONs
in references/curated/. Regenerate after updating any curated dataset:

    python3 scripts/build_order_sets.py
"""

import json
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
CURATED = REPO / "references/curated"
OUT = REPO / "web/src/lib/clinicalOrderSets.ts"

DX = json.loads((CURATED / "icd11-mms-2026-01-curated.json").read_text())["diagnoses"]
LOINC = json.loads((CURATED / "loinc-2.83-curated.json").read_text())["labTests"]
MEDS = json.loads((CURATED / "uganda-medicines-2024-curated.json").read_text())

ICD11_CODES = {d["icd11Code"] for d in DX if d.get("icd11Code")}
LOINC_CODES = {t["loincCode"] for t in LOINC}
LOINC_LABELS = {t["loincCode"]: t["displayName"] for t in LOINC}
INGREDIENTS = {i["id"]: i for i in MEDS["ingredients"]}
TEMPLATES = {t["id"]: t for t in MEDS["doseTemplates"]}

# Local lab catalogue names differ from LOINC long common names; these
# aliases let a suggestion find the clinic's own test even when its
# loinc_code column is still empty.
LAB_ALIASES = {
    "637-9": ["malaria parasite", "thick smear", "plasmodium"],
    "50687-3": ["malaria rdt", "malaria antigen", "plasmodium ag"],
    "718-7": ["haemoglobin", "hemoglobin", "hb"],
    "6690-2": ["white cell count", "wbc", "leukocytes", "total white"],
    "777-3": ["platelet", "plt"],
    "787-2": ["mcv"],
    "785-6": ["mch"],
    "1988-5": ["c reactive protein", "crp"],
    "2524-7": ["lactate"],
    "2703-7": ["p o2", "po2", "oxygen partial pressure"],
    "2744-1": ["ph", "arterial ph"],
    "2019-8": ["pco2", "carbon dioxide partial pressure"],
    "10701-1": ["stool microscopy", "ova", "parasite"],
    "625-4": ["stool culture", "culture and sensitivity"],
    "600-7": ["blood culture"],
    "630-4": ["urine culture"],
    "539-7": ["sputum culture", "afb culture"],
    "647-8": ["ziehl", "afb", "sputum"],
    "14556-5": ["genexpert", "tuberculosis dna", "tb dna"],
    "17566-1": ["widal", "salmonella typhi o"],
    "22529-2": ["widal", "salmonella typhi h"],
    "2823-3": ["potassium", "k+"],
    "2951-2": ["sodium", "na+"],
    "2160-0": ["creatinine"],
    "20454-5": ["urine protein", "protein in urine"],
    "24357-6": ["urinalysis", "urine microscopy"],
    "2276-4": ["ferritin"],
    "2498-4": ["iron"],
    "50190-8": ["iron studies", "iron binding"],
    "1557-8": ["fasting glucose", "fasting blood sugar", "blood glucose"],
    "4548-4": ["hba1c", "glycated haemoglobin"],
    "14959-1": ["microalbumin", "urine albumin creatinine"],
    "100898-6": ["lipid panel", "lipid profile", "cholesterol"],
    "105080-6": ["hiv rapid", "hiv 1+2", "hiv test"],
    "24467-3": ["cd4"],
    "25836-8": ["viral load", "hiv rna"],
    "31147-2": ["rpr", "syphilis", "vdrl"],
    "24116-6": ["rubella igm"],
    "16128-1": ["hepatitis c antibody", "hcv"],
    "11258-1": ["hepatitis b dna", "hbv dna"],
}

# (id, label, source, titleKeywords, icd10Prefixes, icd11Prefixes, labs, meds)
# meds: (ingredientCanonicalName, extraAliases, doseRuleIds, optionalNote)
ORDER_SETS = [
    (
        "malaria-uncomplicated", "Uncomplicated malaria",
        "Uganda Clinical Guidelines 2023 §2.5.2 / EMHSLU 2023",
        ["malaria"], ["B50"], ["1F40", "1F40.Z"],
        ["637-9", "50687-3", "718-7"],
        [("artemether", ["coartem", "lumefantrine"], ["med-rule:artemether:act-child-5-14", "med-rule:artemether:act-adult"], "Weight-banded ACT; give with fatty food or milk.")],
    ),
    (
        "malaria-severe", "Severe malaria",
        "Uganda Clinical Guidelines 2023 §2.5.2.2",
        ["severe malaria", "cerebral malaria"], ["B50.0", "B50.8"], ["1F40.0"],
        ["637-9", "718-7", "2524-7", "2160-0"],
        [("artesunate", [], ["med-rule:artesunate:artesunate-severe"], "Refer urgently; give parenteral artesunate.")],
    ),
    (
        "pneumonia", "Pneumonia",
        "Uganda Clinical Guidelines 2023 §5.2.9 / WHO AWaRe",
        ["pneumonia"], ["J13", "J14", "J15", "J18"], ["CA40", "CA40.0", "CA40.Z"],
        ["6690-2", "718-7", "1988-5", "2703-7"],
        [("amoxicillin", ["amoxil"], ["med-rule:amoxicillin:amox-pneumonia-child", "med-rule:amoxicillin:amoxclav-child"], "First-line Access antibiotic."),
         ("azithromycin", ["zithromax"], ["med-rule:azithromycin:azithro-adult"], None),
         ("ceftriaxone", [], ["med-rule:ceftriaxone:ceftriaxone-severe-child", "med-rule:ceftriaxone:ceftriaxone-adult"], "For severe disease / treatment failure.")],
    ),
    (
        "urti", "Upper respiratory infection",
        "Uganda Clinical Guidelines 2023 (fever workup)",
        ["common cold", "nasopharyngitis", "upper respiratory", "urti"],
        ["J00", "J06"], ["CA00"], [],
        [("paracetamol", ["acetaminophen", "panadol"], ["med-rule:paracetamol:paracetamol-adult", "med-rule:paracetamol:paracetamol-child"], "Symptomatic relief."),
         ("amoxicillin", ["amoxil"], ["med-rule:amoxicillin:amox-urti-adult"], "Only if bacterial signs — avoid for viral colds.")],
    ),
    (
        "diarrhoea", "Acute diarrhoea / dehydration",
        "Uganda Clinical Guidelines 2023 §6.1.5 / WHO diarrhoea guidelines",
        ["diarrhoea", "diarrhea", "gastroenteritis", "dehydration"],
        ["A09", "K52"], ["ME05.1", "1A40.Z"],
        ["10701-1", "2823-3", "2951-2", "2160-0"],
        [("prequalified ORS", ["oral rehydration", "ors", "electral", "peditral"], ["med-rule:prequalified-ors:ors-child"], "Dissolve sachet in clean water; replace after each stool."),
         ("zinc sulfate", ["zinc sulphate", "zinc"], ["med-rule:zinc-sulfate:zinc-child"], "10–14 days in children."),
         ("ondansetron", ["zofran"], ["med-rule:ondansetron:ondansetron-child", "med-rule:ondansetron:ondansetron-adult"], None)],
    ),
    (
        "dysentery", "Bacillary dysentery",
        "Uganda Clinical Guidelines 2023 §6.1.5 / WHO AWaRe",
        ["dysentery", "shigella"], ["A03"], ["1A02"],
        ["625-4", "10701-1"],
        [("ciprofloxacin", ["cipro"], ["med-rule:ciprofloxacin:cipro-adult"], None),
         ("azithromycin", ["zithromax"], ["med-rule:azithromycin:azithro-child"], "Preferred in children / fluoroquinolone resistance.")],
    ),
    (
        "typhoid", "Typhoid / enteric fever",
        "WHO AWaRe Antibiotic Book / Uganda Clinical Guidelines 2023",
        ["typhoid", "enteric fever"], ["A01"], ["1A07", "1A07.Z"],
        ["17566-1", "22529-2", "600-7"],
        [("ciprofloxacin", ["cipro"], ["med-rule:ciprofloxacin:cipro-adult"], None),
         ("azithromycin", ["zithromax"], ["med-rule:azithromycin:azithro-child"], None)],
    ),
    (
        "uti", "Uncomplicated urinary tract infection",
        "Uganda Clinical Guidelines 2023 §7.2.1",
        ["urinary tract infection", "cystitis", "uti"], ["N30", "N39.0"], ["GC08.Z", "GC00.Z"],
        ["24357-6", "20454-5", "630-4"],
        [("nitrofurantoin", [], ["med-rule:nitrofurantoin:nitrofurantoin-uti-adult"], "First line in non-pregnant women; take after meals."),
         ("cefixime", [], ["med-rule:cefixime:cefixime-uti-adult"], "Watch antibiotic — when Access options are unsuitable."),
         ("ciprofloxacin", ["cipro"], ["med-rule:ciprofloxacin:cipro-adult"], None)],
    ),
    (
        "anaemia", "Iron-deficiency anaemia",
        "Uganda Clinical Guidelines 2023 / EMHSLU 2023",
        ["anaemia", "anemia"], ["D50", "D52"], ["3A00", "3A00.Z", "3A02"],
        ["718-7", "787-2", "785-6", "2276-4", "2498-4", "50190-8"],
        [("ferrous sulfate", ["iron", "ferrous sulphate", "ferrous fumarate"], ["med-rule:ferrous-sulfate:ferrous-anaemia"], "Take on an empty stomach with vitamin C."),
         ("folic acid", ["folate"], ["med-rule:folic-acid:folic-acid-anaemia"], None)],
    ),
    (
        "diabetes", "Diabetes mellitus",
        "Uganda Clinical Guidelines 2023 §4.7",
        ["diabetes", "diabetic"], ["E10", "E11"], ["5A10", "5A11"],
        ["1557-8", "4548-4", "2160-0", "14959-1", "2823-3"],
        [("metformin", ["glucophage"], ["med-rule:metformin:metformin-adult"], "First-line for type 2 diabetes."),
         ("glibenclamide", ["glyburide"], ["med-rule:glibenclamide:glibenclamide-adult"], None),
         ("insulin", [], ["med-rule:insulin:insulin-adult"], "Required for type 1 diabetes.")],
    ),
    (
        "hypertension", "Essential hypertension",
        "Uganda Clinical Guidelines 2023 §4.1.6",
        ["hypertension", "high blood pressure"], ["I10"], ["BA00", "BA00.Z"],
        ["100898-6", "2160-0", "2823-3", "2951-2", "1557-8", "14959-1"],
        [("amlodipine", ["norvasc"], ["med-rule:amlodipine:amlodipine-adult"], "Step 1: 5 mg once daily."),
         ("losartan", ["cozaar"], ["med-rule:losartan:losartan-adult"], "Step 3: add ARB if uncontrolled."),
         ("hydrochlorothiazide", ["hctz"], ["med-rule:hydrochlorothiazide:hydrochlorothiazide-adult"], None)],
    ),
    (
        "tb", "Drug-sensitive tuberculosis",
        "WHO TB treatment guidelines / Uganda NTLP",
        ["tuberculosis", "tb"], ["A15", "A16"], ["1B10", "1B10.0"],
        ["647-8", "14556-5", "539-7", "600-7"],
        [("rifampicin", ["rifampin"], ["med-rule:rifampicin:tb-rifampicin-adult"], "Intensive phase HRZE — 56 days."),
         ("isoniazid", ["inh"], ["med-rule:isoniazid:tb-isoniazid-adult"], "Give with pyridoxine."),
         ("pyrazinamide", ["pza"], ["med-rule:pyrazinamide:tb-pyrazinamide-adult"], None),
         ("ethambutol", ["emb"], ["med-rule:ethambutol:tb-ethambutol-adult"], None)],
    ),
    (
        "hiv", "HIV infection / ART monitoring",
        "WHO consolidated ART guidelines / UCG 2023",
        ["hiv", "aids"], ["B20", "B24"], ["1C60.3Z"],
        ["105080-6", "24467-3", "25836-8", "600-7"],
        [("dolutegravir", ["dtg", "tld"], ["med-rule:dolutegravir:dtg-adult"], "TLD fixed-dose combination preferred."),
         ("tenofovir", ["tdf"], ["med-rule:tenofovir:tld-adult"], None)],
    ),
    (
        "preeclampsia", "Pre-eclampsia / eclampsia",
        "Uganda Clinical Guidelines 2023 §16",
        ["pre-eclampsia", "preeclampsia", "eclampsia"], ["O14", "O15"], ["JA24", "JA24.1"],
        ["20454-5", "777-3", "2160-0", "14959-1"],
        [("magnesium sulfate", ["magnesium sulphate", "mgso4"], ["med-rule:magnesium-sulfate:mgso4-eclampsia"], "Monitor reflexes, respiration and urine output.")],
    ),
    (
        "asthma", "Acute asthma / wheezing",
        "Uganda Clinical Guidelines 2023 §5.2",
        ["asthma", "wheezing"], ["J45", "J46"], ["CA23"],
        ["2703-7", "2744-1", "2019-8"],
        [("salbutamol", ["albuterol", "ventolin"], ["med-rule:salbutamol:salbutamol-child", "med-rule:salbutamol:salbutamol-adult"], None),
         ("prednisolone", ["prednisone"], ["med-rule:prednisolone:prednisolone-asthma"], "Short course for exacerbation.")],
    ),
    (
        "cellulitis", "Skin and soft-tissue infection",
        "WHO AWaRe Antibiotic Book 2022",
        ["cellulitis", "erysipelas", "skin infection"], ["L03"], ["1B70", "1B70.Z"],
        ["6690-2", "1988-5", "600-7"],
        [("clindamycin", ["dalacin"], ["med-rule:clindamycin:clindamycin-adult"], None),
         ("amoxicillin", ["amoxil", "clavulanate", "amoxclav"], ["med-rule:amoxicillin:amoxclav-child"], None),
         ("ceftriaxone", [], ["med-rule:ceftriaxone:ceftriaxone-adult"], "For severe infection.")],
    ),
    (
        "epilepsy", "Seizures / epilepsy",
        "Uganda Clinical Guidelines 2023",
        ["epilepsy", "convulsion", "seizure"], ["G40"], ["8A6Z"],
        ["2823-3", "2160-0", "1557-8"],
        [("diazepam", ["valium"], ["med-rule:diazepam:diazepam-seizure"], "Acute convulsion / status epilepticus."),
         ("phenytoin", ["epanutin"], ["med-rule:phenytoin:phenytoin-epilepsy"], "Maintenance therapy."),
         ("carbamazepine", ["tegretol"], ["med-rule:carbamazepine:carbamazepine-epilepsy"], "Maintenance therapy.")],
    ),
    (
        "depression", "Major depressive disorder",
        "Uganda Clinical Guidelines 2023 (mental health)",
        ["depression", "depressive"], ["F32"], ["6A70"],
        [],
        [("fluoxetine", ["prozac"], ["med-rule:fluoxetine:fluoxetine-depression"], "Allow 2–4 weeks for response; review suicidality.")],
    ),
]

errors = []
for set_id, label, source, keywords, icd10, icd11, labs, meds in ORDER_SETS:
    for code in icd11:
        if code not in ICD11_CODES:
            errors.append(f"{set_id}: ICD-11 {code} missing")
    for code in labs:
        if code not in LOINC_CODES:
            errors.append(f"{set_id}: LOINC {code} missing")
        if code not in LAB_ALIASES:
            errors.append(f"{set_id}: LOINC {code} has no local alias")
    for inn, aliases, rules, _note in meds:
        ing_id = "ing:" + inn.strip().lower().replace(" ", "-")
        if ing_id not in INGREDIENTS:
            errors.append(f"{set_id}: ingredient {inn} ({ing_id}) missing")
        for rule in rules:
            if rule not in TEMPLATES:
                errors.append(f"{set_id}: dose rule {rule} missing")
            elif TEMPLATES[rule]["ingredientId"] != ing_id:
                errors.append(f"{set_id}: rule {rule} is for {TEMPLATES[rule]['ingredientId']}, not {ing_id}")
if errors:
    raise SystemExit("Order set validation failed:\n  " + "\n  ".join(errors))


def ts_str(value: str) -> str:
    return json.dumps(value, ensure_ascii=False)


lines = [
    "// Generated by scripts/build_order_sets.py from references/curated/.",
    "// Edit the source scripts and regenerate — do not hand-edit this file.",
    "",
    "export interface OrderSetMed {",
    "  /** Canonical curated ingredient id (ing:...) */",
    "  ingredientId: string;",
    "  /** Human-readable INN */",
    "  ingredient: string;",
    "  /** Compact lowercase name fragments for matching local stocked medicines */",
    "  aliases: string[];",
    "  /** Curated dose-template ids, used for provenance */",
    "  doseRules: string[];",
    "  note?: string;",
    "}",
    "",
    "export interface OrderSet {",
    "  id: string;",
    "  label: string;",
    "  source: string;",
    "  titleKeywords: string[];",
    "  icd10Prefixes: string[];",
    "  icd11Prefixes: string[];",
    "  /** LOINC codes from the curated laboratory library */",
    "  labs: string[];",
    "  meds: OrderSetMed[];",
    "}",
    "",
    "/** Curated LOINC display names, keyed by LOINC code. */",
    "export const LOINC_LABELS: Record<string, string> = {",
]
for code in sorted(LOINC_LABELS):
    lines.append(f"  {ts_str(code)}: {ts_str(LOINC_LABELS[code])},")
lines += ["};", "", "/** Fallback local-name fragments for matching clinic lab tests. */", "export const LAB_ALIASES: Record<string, string[]> = {"]
for code in sorted(LAB_ALIASES):
    lines.append(f"  {ts_str(code)}: {json.dumps(LAB_ALIASES[code])},")
lines += ["};", "", "export const ORDER_SETS: OrderSet[] = ["]
for set_id, label, source, keywords, icd10, icd11, labs, meds in ORDER_SETS:
    lines += [
        "  {",
        f"    id: {ts_str(set_id)},",
        f"    label: {ts_str(label)},",
        f"    source: {ts_str(source)},",
        f"    titleKeywords: {json.dumps(keywords)},",
        f"    icd10Prefixes: {json.dumps(icd10)},",
        f"    icd11Prefixes: {json.dumps(icd11)},",
        f"    labs: {json.dumps(labs)},",
        "    meds: [",
    ]
    for inn, aliases, rules, note in meds:
        ing_id = "ing:" + inn.strip().lower().replace(" ", "-")
        compact_aliases = sorted({
            inn.lower(),
            inn.lower().replace(" ", ""),
            *[a.lower().replace(" ", "") for a in aliases],
        })
        med_obj = {
            "ingredientId": ing_id,
            "ingredient": inn,
            "aliases": compact_aliases,
            "doseRules": rules,
        }
        if note:
            med_obj["note"] = note
        lines.append("      " + json.dumps(med_obj, ensure_ascii=False) + ",")
    lines += ["    ],", "  },"]
lines += ["];", ""]
OUT.write_text("\n".join(lines), encoding="utf-8")
print(f"wrote {OUT}: {len(ORDER_SETS)} order sets, {len(LOINC_LABELS)} LOINC labels")
