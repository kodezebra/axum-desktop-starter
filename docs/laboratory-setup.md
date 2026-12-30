# Laboratory setup guide

How the laboratory catalogue is organised, how to create tests and panels
(the urinalysis example), how reference ranges work, and how to bring in
LOINC.

---

## 1. Two layers, one working list

| Layer | Where it lives | What it holds |
|---|---|---|
| **Standard reference library** | `references.sqlite` | Reusable standard lab tests, LOINC terms, units, default intervals |
| **Facility configuration** | `app.sqlite` | Which standard entries this facility enables, local names, local intervals |
| **Local laboratory catalogue** | `app.sqlite` (`lab_tests`) | The working list the Laboratory screen and orders actually use; includes facility-created tests |

Enabling a standard entry creates or activates its local working copy.
Disabling hides it. A reference update never edits orders or results:
those rows snapshot the test name, code, unit and range at the time they
were recorded.

**Roles:** `ADMIN` can do everything. `LABORATORY` configures laboratory
references and the catalogue. `CLINICIAN` orders tests. Any signed-in user
can read the reference list.

---

## 2. Quick start: enable only what your lab offers

1. Sign in and open **Reference Library → Laboratory**.
2. Choose **All standard** and search, e.g. `urinalysis`.
3. Press **Enable** on the tests you offer. Press **Disable** on the rest.
4. Use **Active** to review what the lab currently offers.

The built-in catalogue is seeded from the clinic's paper request form, so
on an upgraded installation most common tests already exist locally.
A **brand-new installation starts with the diagnosis and laboratory
catalogues disabled** – enable what you offer here. Enabling is mainly
for a fresh install, imported LOINC/ICD data, or tests you previously
disabled.

To rename something for your facility without changing the standard:
**Configure → Display name → Save**. **Restore standard** puts it back.

---

## 3. Anatomy of a laboratory test

Open **Laboratory → Catalogue & prices → New test** (or edit an existing
one). Fields:

| Field | Meaning |
|---|---|
| Display name | What staff and patients see (only required field) |
| Category | Groups the picker, e.g. `Hematology`, `Microbiology` |
| Specimen | Blood, Urine, Stool, Swab, Sputum… |
| Tube | EDTA, Plain, Fluoride, Citrate or Other |
| Result type | `NUMERIC`, `CODED`, `TEXT` or `PANEL` |
| Unit | e.g. `g/dL`, `mmol/L`, `×10⁹/L` |
| Normal range | Low/high and/or free text |
| Critical limits | Low/high values that trigger a critical flag |
| Allowed values | CODED results only, e.g. `Negative, Trace, 1+, 2+, 3+` |
| Normal values | Which allowed values count as normal |
| Quick comments | Up to 12 one-click phrases for the result box |
| Price | Charge for the test (UGX); panels priced 0 sum their components |
| LOINC / synonyms | Optional; improves search and mapping |
| Group parts | PANEL only: the component tests |

### Result types

- **NUMERIC** – a number with unit and optional range/critical limits.
- **CODED** – one of the allowed values (`Negative`, `Positive 2+`…). The
  normal values decide the flag.
- **TEXT** – free text (microscopy descriptions, cultures, imaging).
- **PANEL** – a bundle of other tests. It has no result of its own.

Flags are computed from the values *snapshotted at result entry*:

- `LL` / `HH` – below/above a critical limit (verification requires who
  was notified).
- `L` / `H` – outside the normal range.
- `N` – inside the normal range.
- `POS` / `NEG` / `A` – coded results.

---

## 4. Create a simple test

**UI:** Laboratory → Catalogue & prices → New test → fill the fields →
Save. Set the price afterwards in the same table if needed.

**API** (the server is on `127.0.0.1:8899` by default):

```bash
# Log in once; the session cookie is stored in cookies.txt
curl -c cookies.txt -X POST http://127.0.0.1:8899/api/v1/auth/login \
  -H 'content-type: application/json' \
  -d '{"username":"admin","credential":"YOUR-PASSWORD"}'

curl -b cookies.txt -X POST http://127.0.0.1:8899/api/v1/lab-tests \
  -H 'content-type: application/json' \
  -d '{
    "display_name": "Urine Ketones",
    "category": "Microbiology",
    "specimen_type": "Urine",
    "value_type": "CODED",
    "allowed_values": ["Negative", "Trace", "1+", "2+", "3+"],
    "normal_values": ["Negative"],
    "synonyms": "ketones;ketone bodies",
    "price_ugx": 0
  }'
```

The request can also use `x-app-session: <token>` instead of the cookie
(the login response returns the token).

Validation rules worth knowing:

- CODED needs at least one allowed value, and every normal value must be
  one of the allowed values.
- PANEL needs at least one component.
- Normal-range low must not exceed high; same for critical limits.
- Price cannot be negative.

---

## 5. Panels: urinalysis with many components

A panel is just a test with **Result type = PANEL** and a list of
component tests. When the panel is ordered, every component expands into
its own result line. Panels cannot contain another panel in this version:
if you want a "super panel", add the individual parts directly.

### What is already there

The built-in catalogue contains:

- `LAB-URO` **Urinalysis** (panel) with components: urine protein, blood,
  glucose, leukocytes, nitrites, pH, specific gravity.
- `LAB-URMICRO` **Urine Analysis + Microscopy + Culture** as a TEXT test.
- `LAB-UR-*` single components (`LAB-UR-PROT`, `LAB-UR-BLOOD`,
  `LAB-UR-GLU`, `LAB-UR-LEU`, `LAB-UR-NIT`, `LAB-UR-PH`, `LAB-UR-SG`).

So the fastest urinalysis setup is: use `LAB-URO` (already active in the
catalogue), set prices for its components (the panel is priced 0 and sums
them), and order it.

### Extend urinalysis with microscopy

1. Create the missing components as normal tests, e.g.
   `Urine RBC (Microscopy)` NUMERIC unit `/hpf`,
   `Urine WBC (Microscopy)` NUMERIC unit `/hpf`,
   `Urine Casts` TEXT,
   `Urine Crystals` TEXT,
   `Urine Bacteria` CODED (`None`, `Few`, `Moderate`, `Many`).
2. Open **Catalogue & prices**, find `Urinalysis`, press **Edit**.
3. In the group-parts builder add the new components (and any existing
   ones you want). Save.
4. Set each component's price in the price column.

The edit form refuses to add a panel as a part, so include urine
microscopy parts directly.

### Create a complete custom panel

**UI:** New test → name `Urinalysis + Microscopy` → Result type `PANEL` →
specimen `Urine` → add parts:

| Component | Type | Example values |
|---|---|---|
| Urine Colour | TEXT | Yellow, Amber, Red |
| Urine Appearance | TEXT | Clear, Cloudy |
| Urine pH | NUMERIC, unit pH | 4.5 – 8.0 |
| Urine Specific Gravity | NUMERIC | 1.003 – 1.030 |
| Urine Protein | CODED | Negative, Trace, 1+, 2+, 3+ |
| Urine Glucose | CODED | Negative, Trace, 1+, 2+, 3+ |
| Urine Ketones | CODED | Negative, Trace, 1+, 2+, 3+ |
| Urine Blood | CODED | Negative, Trace, 1+, 2+, 3+ |
| Urine Leukocytes | CODED | Negative, Positive |
| Urine Nitrite | CODED | Negative, Positive |
| Urine RBC (Microscopy) | NUMERIC, /hpf | 0 – 5 |
| Urine WBC (Microscopy) | NUMERIC, /hpf | 0 – 5 |
| Urine Epithelial Cells | CODED | None, Few, Moderate, Many |
| Urine Casts | TEXT | Hyaline casts |
| Urine Crystals | TEXT | Calcium oxalate |
| Urine Bacteria | CODED | None, Few, Moderate, Many |

Keep the panel price at 0 if you want the invoice to show each component's
price; set a panel price to charge one lump sum instead.

**API equivalent:**

```bash
# 1. Create the components (repeat per test)
curl -b cookies.txt -X POST http://127.0.0.1:8899/api/v1/lab-tests \
  -H 'content-type: application/json' \
  -d '{"display_name":"Urine RBC (Microscopy)","category":"Microbiology",
       "specimen_type":"Urine","value_type":"NUMERIC","unit":"/hpf",
       "ref_low":0,"ref_high":5}'

# 2. Create the panel with the component ids returned above
curl -b cookies.txt -X POST http://127.0.0.1:8899/api/v1/lab-tests \
  -H 'content-type: application/json' \
  -d '{"display_name":"Urinalysis + Microscopy","category":"Microbiology",
       "specimen_type":"Urine","value_type":"PANEL","price_ugx":0,
       "component_ids":["<uuid>","<uuid>","<uuid>"]}'
```

### Ordering and working a panel

1. Consultation or Laboratory → **New order** → pick the panel.
2. Record the sample (urine, container/tube).
3. Enter a value for each expanded component.
4. Verify the order. Verification is refused while a critical result has
   no "notified to" name, and the charge posts to the encounter invoice
   only when every component is verified.

---

## 6. Reference intervals by age, sex, population or method

The simple range on the test is the default. For more precise ranges use
the facility interval API (the UI for this is not built yet):

```bash
# List active intervals of a local test
curl -b cookies.txt http://127.0.0.1:8899/api/v1/references/labs/<local-test-id>/intervals

# Add one: female, 0-24 months
curl -b cookies.txt -X POST \
  http://127.0.0.1:8899/api/v1/references/labs/<local-test-id>/intervals \
  -H 'content-type: application/json' \
  -d '{"ageMinMonths":0,"ageMaxMonths":24,"sex":"F","population":"",
       "method":"","unit":"g/dL","low":11.0,"high":15.0,
       "criticalLow":5.0,"criticalHigh":20.0}'

# Remove (soft: the row is kept for history)
curl -b cookies.txt -X DELETE \
  http://127.0.0.1:8899/api/v1/references/labs/<local-test-id>/intervals/<interval-id>
```

Resolution when a result is entered:

1. Sex-specific intervals beat generic ones.
2. Then the narrowest matching age band wins.
3. Unknown age only uses intervals with no age limits.
4. If nothing matches, the test's own range is used.

The chosen unit/range/critical limits are copied onto the result, so
changing intervals later never rewrites previously verified results.

---

## 7. Importing LOINC

LOINC arrives as a release (zip/folder of CSVs), not as our JSON. Convert
first, then import in the UI:

```bash
python3 scripts/loinc_to_dataset.py /path/to/loinc-release loinc.json --version 2.80
```

Reference Library → **Reference datasets → Import dataset…** (ADMIN) →
choose `loinc.json`. The import is transactional: a bad file changes
nothing and appears as `FAILED` in the recent-imports list.

After importing, LOINC terms exist in the standard library but are **not
automatically enabled** as local tests. Enable the ones you offer in the
Laboratory tab. If a LOINC term collides with an existing local test
(same local code, or the same LOINC code already carried by a local test),
enabling is refused with a conflict message: archive or rename the local
test first. This prevents duplicate lab entries.

LOINC brings codes, names, synonyms, specimen, class and example units.
It does **not** bring reference ranges, prices or critical limits.

---

## 8. Disable vs archive vs restore

| Action | Where | Effect |
|---|---|---|
| Disable | Reference Library → Configure | Hides the standard entry for this facility; the local row is deactivated |
| Restore standard | Reference Library → Configure | Removes local overrides and re-enables |
| Archive | Laboratory → Catalogue & prices | Hides a local test (it cannot be ordered); orders/results keep their snapshots |
| Restore | Laboratory → Catalogue & prices (archived filter) | Brings the test back |

Nothing that has been used in an order or result is ever deleted.

---

## 9. Troubleshooting

| Symptom | Cause / fix |
|---|---|
| "a local lab test already uses code …" | A local test owns the code. Rename/archive it, then enable the standard entry |
| "a local lab test already carries LOINC …" | The LOINC is already mapped; use the existing test instead of enabling a duplicate |
| Panel edit refuses a part | Panels cannot contain panels, and archived parts are rejected; add the inner active parts directly or restore the archived one |
| Test missing from the order picker | It is inactive/archived, or has no price when the picker is in priced-only mode |
| CODED result cannot be saved | The value is not in the allowed list; edit the test definition or pick an allowed value |
| Verification blocked | A critical result needs "notified to" before verifying |
| Invoice shows 0 for a panel | Panel and components are all priced 0; set component prices |
| Result has no flag | The test has no range/normal values, or the result type is TEXT |

---

## 10. API cheat sheet

All routes need a session cookie or `x-app-session`.

```
GET    /api/v1/lab-tests?q=&category=&active=&limit=&priced=
POST   /api/v1/lab-tests
GET    /api/v1/lab-tests/{id}
PUT    /api/v1/lab-tests/{id}
PUT    /api/v1/lab-tests/{id}/price          {"price_ugx": 5000}
POST   /api/v1/lab-tests/{id}/archive
POST   /api/v1/lab-tests/{id}/restore
POST   /api/v1/lab-orders                   {patient_id, encounter_id?, test_ids, priority?, reason?}
GET    /api/v1/lab-orders?status=&patient_id=
GET    /api/v1/lab-orders/{id}
POST   /api/v1/lab-orders/{id}/samples
POST   /api/v1/lab-orders/{id}/results       {component_test_id, value_numeric|value_text|value_code}
POST   /api/v1/lab-orders/{id}/verify        {comment?, critical_notified_to?}
POST   /api/v1/lab-results/{id}/amend        {reason, value_...}

GET    /api/v1/references/labs?q=&limit=
GET    /api/v1/references/search?q=&kind=lab_test
PUT    /api/v1/references/facility/lab_test/{standard_id}
DELETE /api/v1/references/facility/lab_test/{standard_id}
GET    /api/v1/references/labs/{local_test_id}/intervals
POST   /api/v1/references/labs/{local_test_id}/intervals
DELETE /api/v1/references/labs/{local_test_id}/intervals/{interval_id}
GET    /api/v1/references/datasets
POST   /api/v1/references/import            (ADMIN, JSON dataset)
```
