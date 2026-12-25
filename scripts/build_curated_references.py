#!/usr/bin/env python3
"""Build the curated (lean) reference datasets for this clinic.

Outputs (into references/curated/, gitignored — regenerate any time):

    loinc-<version>-curated.json        LOINC terms for the seed catalogue
    icd11-mms-<release>-curated.json    ICD-11 MMS lean subset
    MANIFEST.json                       counts, hashes, selection record

LOINC curation: one canonical ACTIVE laboratory term per test on the
paper laboratory request form (crates/app-core/src/domain/lab_catalog.rs
SEED_TESTS), chosen to match the seed specimen/unit/method — e.g. the
thick-film malaria term, the Ziehl-Neelsen sputum term, test-strip urine
terms — plus the matching LOINC panels and a short list of common
additions (HbA1c, CRP, GeneXpert, malaria antigen, HIV rapid assay).
Seed entries with no clean LOINC term (creatinine clearance, cavity-fluid
cytology, write-in, imaging, facility packages) stay unmapped on purpose.

ICD-11 curation: just the common diagnoses — the seeded local
diagnosis catalogue (727 ICD-10 descriptions in app.sqlite) matched
against the WHO ICD-11 search API (scripts/fetch_icd11_common.py),
plus the matched entries' parent chapters/blocks. Unmatched
descriptions are listed in icd11-match-report.json; they remain
available from the built-in ICD-10 catalogue and as facility customs.

Credentials: ICD11_CLIENT_ID / ICD11_CLIENT_SECRET from the environment,
or from a repo-root .env file ("KEY: value" or "KEY=value" lines,
case-insensitive). Values are never printed. LOINC needs the release
zip downloaded from loinc.org (default ~/Downloads/Loinc_2.83.zip).

Usage:
    python3 scripts/build_curated_references.py [--skip-icd|--skip-loinc]
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent

# Seed test code (lab_catalog.rs) -> curated LOINC code(s). First code is
# the primary mapping for that seed test.
SEED_TO_LOINC = {
    "LAB-HB": ["718-7"],
    "LAB-WBC": ["6690-2"],
    "LAB-PLT": ["777-3"],
    "LAB-RBC": ["26450-7"],
    "LAB-PCV": ["4544-3"],
    "LAB-MCV": ["787-8"],
    "LAB-MCH": ["785-6"],
    "LAB-MCHC": ["786-4"],
    "LAB-ESR": ["30341-2"],
    "LAB-SICKLE": ["104795-0"],
    "LAB-HBE": ["43113-0"],
    "LAB-ABO": ["882-1"],
    "LAB-MALARIA": ["637-9"],
    "LAB-WIDAL": ["17566-1", "22529-2"],
    "LAB-BRUC": ["22159-8"],
    "LAB-RF": ["11572-5"],
    "LAB-HIV-ELISA": ["105080-6"],
    "LAB-HIV-SCR": ["7918-6"],
    "LAB-CD4": ["24467-3"],
    "LAB-RPR": ["22461-8"],
    "LAB-TPHA": ["22587-0"],
    "LAB-HBSAG": ["5195-3"],
    "LAB-HEPC": ["16128-1"],
    "LAB-PREG": ["2106-3"],
    "LAB-CHLAM": ["21613-5"],
    "LAB-HPYL": ["22310-7"],
    "LAB-RBS": ["2339-0"],
    "LAB-FBS": ["1557-8"],
    "LAB-PPBS": ["87422-2"],
    "LAB-GTT": ["21004-7"],
    "LAB-CA": ["17861-6"],
    "LAB-URIC": ["3084-1"],
    "LAB-TP": ["2885-2"],
    "LAB-CREA": ["2160-0"],
    "LAB-UREA": ["6299-2"],
    "LAB-NA": ["2951-2"],
    "LAB-K": ["2823-3"],
    "LAB-CL": ["2075-0"],
    "LAB-CK": ["2157-6"],
    "LAB-LDH": ["14804-9"],
    "LAB-CKMB": ["13969-1"],
    "LAB-TROP": ["10839-9"],
    "LAB-BILIT": ["1975-2"],
    "LAB-BILID": ["1968-7"],
    "LAB-ALP": ["6768-6"],
    "LAB-ALT": ["1742-6"],
    "LAB-GGT": ["2324-2"],
    "LAB-ALB": ["1751-7"],
    "LAB-AMYS": ["1798-8"],
    "LAB-AMYU": ["1799-6"],
    "LAB-TC": ["2093-3"],
    "LAB-HDL": ["2085-9"],
    "LAB-LDL": ["2089-1"],
    "LAB-TG": ["2571-8"],
    "LAB-PSA": ["2857-1"],
    "LAB-UR-PROT": ["20454-5"],
    "LAB-UR-BLOOD": ["5794-3"],
    "LAB-UR-GLU": ["25428-4"],
    "LAB-UR-LEU": ["5799-2"],
    "LAB-UR-NIT": ["5802-4"],
    "LAB-UR-PH": ["5803-2"],
    "LAB-UR-SG": ["2965-2"],
    "LAB-URMICRO": ["630-4"],
    "LAB-STOOLMIC": ["10701-1"],
    "LAB-STOOLCS": ["625-4"],
    "LAB-CRYPTO": ["20781-1"],
    "LAB-OCC": ["50196-5"],
    "LAB-SWABC": ["6462-6"],
    "LAB-SPUTZN": ["647-8"],
    "LAB-BCULT": ["600-7"],
    "LAB-MYCO": ["575-1"],
    "LAB-PAP": ["47528-5"],
    "LAB-HIST": ["11529-5"],
    "LAB-CBC": ["58410-2"],
    "LAB-ELEC": ["55231-5"],
    "LAB-LFT": ["24325-3"],
    "LAB-LIPID": ["100898-6"],
    "LAB-URO": ["24357-6"],
}

# Common clinic terms with no seed-test counterpart (or panel children
# worth keeping alongside their panel).
ADDITIONS = {
    "4548-4": "Hemoglobin A1c/Hemoglobin.total in Blood (HbA1c)",
    "1988-5": "C reactive protein [Mass/volume] in Serum or Plasma (CRP)",
    "14135-8": "CD3+CD8+ (T8 suppressor) cells [#/volume] in Blood (CD8)",
    "50687-3": "Plasmodium sp Ag [Presence] in Blood (malaria RDT)",
    "14556-5": "Mycobacterium tuberculosis DNA in Sputum (GeneXpert)",
    "6598-7": "Troponin T.cardiac [Mass/volume] in Serum or Plasma",
    "80387-4": "HIV 1+2 Ab in Serum, Plasma or Blood by rapid immunoassay",
    "51990-0": "Basic metabolic panel - Blood",
    "57698-3": "Lipid panel with direct LDL - Serum or Plasma",
    "18262-6": "Cholesterol in LDL by direct assay (panel child)",
    "13457-7": "Cholesterol in LDL by calculation (panel child)",
    "1558-6": "Fasting glucose [Mass/volume] in Serum or Plasma",
}

# Seed entries deliberately left unmapped (no clean LOINC laboratory term).
UNMAPPED = {
    "LAB-CRCL": "no discrete creatinine-clearance LOINC term (panel/formula only)",
    "LAB-CAV": "no clean cavity-fluid cytology term in LOINC core",
    "LAB-OTHER": "write-in test by design",
    "LAB-ECKA": "facility package, not a LOINC panel",
    "LAB-ECKB": "facility package, not a LOINC panel",
    "IMG-*": "imaging studies are outside the laboratory LOINC curation",
}


def env_from_dotenv(path: Path) -> dict:
    """ICD credentials from a repo-root .env ('KEY: value' or 'KEY=value')."""
    found = {}
    if not path.exists():
        return found
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        sep = "=" if "=" in line and (":" not in line or line.index("=") < line.index(":")) else ":"
        if sep not in line:
            continue
        key, value = line.split(sep, 1)
        key = key.strip().lower().replace("-", "_").replace(" ", "")
        value = value.strip().split()[0] if value.strip() else ""
        if key == "icd11_client_id" and value:
            found["ICD11_CLIENT_ID"] = value
        elif key == "icd11_client_secret" and value:
            found["ICD11_CLIENT_SECRET"] = value
    return found


def describe(path: Path, payload_key: str) -> dict:
    data = json.loads(path.read_text(encoding="utf-8"))
    return {
        "file": path.name,
        "records": len(data.get(payload_key, [])),
        "bytes": path.stat().st_size,
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        "dataset": data.get("dataset"),
        "version": data.get("version"),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--loinc-zip", default="~/Downloads/Loinc_2.83.zip")
    parser.add_argument("--loinc-version", default="2.83")
    parser.add_argument("--icd-release", default="2026-01")
    parser.add_argument("--icd-db", default="~/.local/share/droryx/app.sqlite",
                        help="app.sqlite whose seeded diagnosis catalogue is matched to ICD-11")
    parser.add_argument("--workers", type=int, default=10)
    parser.add_argument("--out-dir", default="references/curated")
    parser.add_argument("--skip-loinc", action="store_true")
    parser.add_argument("--skip-icd", action="store_true")
    args = parser.parse_args()

    out_dir = (REPO / args.out_dir) if not Path(args.out_dir).is_absolute() else Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    # Preserve sections from a previous partial run (--skip-loinc/--skip-icd).
    manifest_path = out_dir / "MANIFEST.json"
    manifest: dict = {}
    if manifest_path.exists():
        try:
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        except (ValueError, OSError):
            manifest = {}
    manifest.update({"seedToLoinc": SEED_TO_LOINC, "additions": ADDITIONS, "unmapped": UNMAPPED})

    if not args.skip_loinc:
        codes = sorted({c for mapped in SEED_TO_LOINC.values() for c in mapped} | set(ADDITIONS))
        out = out_dir / f"loinc-{args.loinc_version}-curated.json"
        run = [sys.executable, str(REPO / "scripts/loinc_to_dataset.py"),
               str(Path(args.loinc_zip).expanduser()), str(out),
               "--version", args.loinc_version, "--codes", ",".join(codes)]
        subprocess.run(run, check=True)
        manifest["loinc"] = describe(out, "labTests") | {"units": len(json.loads(out.read_text())["units"])}

    if not args.skip_icd:
        env = dict(os.environ)
        for key, value in env_from_dotenv(REPO / ".env").items():
            env.setdefault(key, value)
        if not env.get("ICD11_CLIENT_ID") or not env.get("ICD11_CLIENT_SECRET"):
            print("error: ICD11_CLIENT_ID/SECRET not found in environment or repo-root .env", file=sys.stderr)
            return 1
        out = out_dir / f"icd11-mms-{args.icd_release}-curated.json"
        report_path = out_dir / "icd11-match-report.json"
        run = [sys.executable, "-u", str(REPO / "scripts/fetch_icd11_common.py"), str(out),
               "--release", args.icd_release, "--db", args.icd_db,
               "--workers", str(args.workers), "--report", str(report_path)]
        subprocess.run(run, check=True, env=env)
        report = json.loads(report_path.read_text(encoding="utf-8"))
        manifest["icd11"] = describe(out, "diagnoses") | {
            "matched": len(report["matched"]),
            "unmatched": len(report["unmatched"]),
            "matchReport": report_path.name,
        }

    manifest_path = out_dir / "MANIFEST.json"
    manifest_path.write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8")
    print(f"wrote {manifest_path}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
