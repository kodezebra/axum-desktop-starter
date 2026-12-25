# Curated reference library datasets

Lean standard-library datasets shipped with this product — generated
from the full sources, keeping only what the clinic's paper forms use.
Both JSON files are committed to the repository and **embedded in the
app binary**: on first start the server imports them into
`references.sqlite` automatically (idempotent, so a facility's own
later imports are never overwritten). Clinic users need no scripts,
source files or API keys. Exact record counts, file sizes and SHA-256
hashes are in `MANIFEST.json`.

Regenerate them only when a new LOINC or WHO ICD-11 release is needed;
then rebuild the app so the embedded copies update.

| File | Source | Contents |
|---|---|---|
| `loinc-2.83-curated.json` | LOINC 2.83 release zip (Regenstrief) | One canonical laboratory term per seed test on the paper lab request form (`lab_catalog.rs`), the matching LOINC panels (CBC, electrolytes, hepatic function, lipid, urinalysis, basic metabolic), and common additions (HbA1c, CRP, CD8, malaria antigen, GeneXpert MTB DNA, troponin T, HIV rapid assay). ~100 terms instead of ~100k |
| `icd11-mms-2026-01-curated.json` | WHO ICD-11 MMS 2026-01 API | Just the common diagnoses: ICD-11 equivalents for the seeded local diagnosis catalogue (727 descriptions searched via the WHO search API; see `icd11-match-report.json` for matched/unmatched lists), plus their parent chapters/blocks. Unmatched descriptions remain available from the built-in ICD-10 catalogue; gaps can be added as facility customs |

Deliberately unmapped LOINC seed entries (no clean laboratory term):
creatinine clearance, cavity-fluid cytology, write-in test, the two
executive check-up packages, and imaging studies. The full
seed-test → LOINC mapping table is `seedToLoinc` in `MANIFEST.json`
(and in `scripts/build_curated_references.py`).

## After first start (admin, no scripts needed)

The two datasets are already in **Reference Library → Reference
datasets** — search the library (e.g. `malaria`, `cholera`) to confirm.
Then **Enable** the laboratory tests and diagnoses your facility
offers. Imported terms are *not* auto-enabled, and enabling a term that
duplicates an existing local test is refused with a conflict message —
archive or rename the local test first.

Importing a replacement dataset later is still available via
**Reference datasets → Import dataset…** (transactional: a bad file
changes nothing and shows as `FAILED` in recent imports).

## Regenerate (developer only)

```bash
python3 scripts/build_curated_references.py
# LOINC zip defaults to ~/Downloads/Loinc_2.83.zip (--loinc-zip to change)
# ICD-11 credentials: ICD11_CLIENT_ID / ICD11_CLIENT_SECRET in the
# environment or a repo-root .env file. Never printed, never committed.
# Commit the regenerated JSONs + MANIFEST.json, then rebuild the app.
```

## Licences / attribution

- LOINC® — Regenstrief Institute. Use under the LOINC licence
  (loinc.org/license); keep the attribution in the dataset `license`
  field when redistributing inside permitted bounds.
- ICD-11 MMS — World Health Organization, ICD-11 licence (attribution
  required, no endorsement). Release 2026-01.
