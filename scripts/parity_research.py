#!/usr/bin/env python3
"""Reproducible finite parity controls for Goldbach research candidates.

The output is an experiment record, never a proof artifact. No third-party
packages, network access, or ProofMesh credentials are required.
"""

import argparse
from array import array
import hashlib
import json
import math
import time
from pathlib import Path


SCHEMA = 1
MAX_N = 10_000_000
PROBES = ("reflection_mobius", "bilinear_type2", "short_interval_entropy")
DEFAULT_ROUGHNESS = (0.15, 0.25)


def _reject_json_constant(value):
    raise ValueError(f"non-finite JSON constant: {value}")


def load_candidate(path):
    # Git's Windows checkout may use CRLF even when the committed JSON uses LF.
    if Path(path).stat().st_size > 1_000_000:
        raise ValueError("candidate JSON exceeds 1 MB")
    raw = Path(path).read_bytes().replace(b"\r\n", b"\n")
    spec = json.loads(raw, parse_constant=_reject_json_constant)
    required = {"schema_version", "id", "statement", "target_task", "target_node",
                "node_version", "mode", "even_n", "deduction", "required_saving",
                "missing_inputs", "proof_status"}
    if not isinstance(spec, dict) or not required <= spec.keys():
        raise ValueError("candidate lacks route or statement fields")
    legacy = type(spec["schema_version"]) is int and spec["schema_version"] == SCHEMA and spec["mode"] == "prime_liouville_shift"
    probe = type(spec["schema_version"]) is int and spec["schema_version"] == 2 and spec["mode"] == "probe"
    if not (legacy or probe):
        raise ValueError("unsupported candidate schema or mode")
    if probe and "probe_type" not in spec:
        raise ValueError("probe_type is required for schema 2")
    if legacy and "probe_type" in spec:
        raise ValueError("probe_type requires schema 2")
    if spec["proof_status"] != "numerical":
        raise ValueError("finite experiments must have numerical proof_status")
    for key in ("id", "statement", "target_task", "target_node", "deduction",
                "required_saving"):
        if not isinstance(spec[key], str) or not spec[key].strip():
            raise ValueError(f"invalid {key}")
    if type(spec["node_version"]) is not int or spec["node_version"] < 1:
        raise ValueError("invalid node_version")
    if not isinstance(spec["missing_inputs"], list) or not spec["missing_inputs"]:
        raise ValueError("missing_inputs must be a nonempty list")
    values = spec["even_n"]
    if (not isinstance(values, list) or not values or
            any(type(n) is not int or n < 8 or n > MAX_N or n % 2 for n in values) or
            values != sorted(set(values))):
        raise ValueError(f"even_n must be sorted distinct even integers in [8, {MAX_N}]")
    return spec, hashlib.sha256(raw).hexdigest()


def arithmetic_tables(limit, *, deadline=None):
    """Smallest-prime-factor sieve and exact Liouville signs through limit."""
    spf = array("I", [0]) * (limit + 1)
    primes = []
    for n in range(2, limit + 1):
        if deadline is not None and n % 16384 == 0 and time.monotonic() > deadline:
            raise TimeoutError("research time limit exceeded during sieve")
        if spf[n] == 0:
            spf[n] = n
            primes.append(n)
        for p in primes:
            product = p * n
            if product > limit or p > spf[n]:
                break
            spf[product] = p
    lam = array("b", [0]) * (limit + 1)
    lam[1] = 1
    for n in range(2, limit + 1):
        if deadline is not None and n % 16384 == 0 and time.monotonic() > deadline:
            raise TimeoutError("research time limit exceeded during Liouville table")
        lam[n] = -lam[n // spf[n]]
    return spf, lam


def row(n, spf, lam, *, deadline=None):
    # Restrict both samples to odd candidates 3 <= p < N. The parity control
    # is nu_+(p)=1+lambda(p), and its mass is matched to the prime mass.
    prime_mass = prime_signed = control_mass = control_signed = 0.0
    prime_count = control_count = 0
    for p in range(3, n, 2):
        if deadline is not None and p % 16384 == 3 and time.monotonic() > deadline:
            raise TimeoutError("research time limit exceeded")
        sign = lam[n - p]
        if spf[p] == p:
            weight = math.log(p)
            prime_mass += weight
            prime_signed += weight * sign
            prime_count += 1
        control = 1 + lam[p]
        control_mass += control
        control_signed += control * sign
        if control:
            control_count += 1
    if prime_mass <= 0 or control_mass <= 0:
        raise ValueError("sample has zero prime or control mass")
    prime_mean = prime_signed / prime_mass
    control_mean = control_signed / control_mass
    return {"N": n, "prime_count": prime_count, "control_support_count": control_count,
            "prime_log_mass": prime_mass, "nu_plus_mass": control_mass,
            "nu_plus_scale_to_prime_mass": prime_mass / control_mass,
            "prime_signed_mean": prime_mean, "nu_plus_signed_mean": control_mean,
            "separation": prime_mean - control_mean,
            "normalization": "both signed sums divided by their own total weight on odd 3<=p<N"}


def run(path, *, deadline=None):
    spec, sha = load_candidate(path)
    if spec["schema_version"] == 2:
        return run_probe(spec, sha, deadline=deadline)
    spf, lam = arithmetic_tables(max(spec["even_n"]), deadline=deadline)
    rows = [row(n, spf, lam, deadline=deadline) for n in spec["even_n"]]
    return {"schema_version": SCHEMA, "candidate_id": spec["id"],
            "candidate_sha256": sha, "statement": spec["statement"],
            "target_task": spec["target_task"], "target_node": spec["target_node"],
            "node_version": spec["node_version"], "deduction": spec["deduction"],
            "required_saving": spec["required_saving"],
            "missing_inputs": spec["missing_inputs"], "proof_status": "numerical",
            "method": "exact integer Liouville sieve; log-weighted primes; matched-mass 1+lambda control",
            "quantifiers_tested": "only listed finite even N; no uniform or asymptotic inference",
            "rows": rows}


def _rough_weight(k, spf, lam, threshold):
    # k=1 is excluded. Every surviving composite has even Omega and P^-(k)>z.
    return 2 if k > 1 and spf[k] != k and spf[k] > threshold and lam[k] == 1 else 0


def _weights(k, spf, lam, threshold):
    return (math.log(k) if k > 1 and spf[k] == k else 0.0,
            1 + lam[k] if k > 1 else 0, _rough_weight(k, spf, lam, threshold))


def _weighted_values(masses, signed):
    return [(total / mass if mass else None, mass)
            for total, mass in zip(signed, masses)]


def _reflection(n, spf, lam, threshold, spec, deadline):
    masses = [0.0, 0.0, 0.0]
    signed = [0.0, 0.0, 0.0]
    shift = spec.get("shift", 0)
    for k in range(3, n, 2):
        if k % 16384 == 3 and time.monotonic() > deadline:
            raise TimeoutError("research time limit exceeded")
        reflected = n + shift - k
        if reflected < 1 or reflected > len(lam) - 1:
            continue
        sign = (1 if spf[k] <= spec.get("small_prime_cutoff", 3) else -1) if spec.get("statistic") == "small_factor" else lam[reflected]
        for i, weight in enumerate(_weights(k, spf, lam, threshold)):
            masses[i] += weight
            signed[i] += weight * sign
    values = _weighted_values(masses, signed)
    return values, {"residue_mod_6": n % 6, "shift": shift,
                    "prime_variance": 1 - values[0][0] ** 2 if values[0][0] is not None else None}


def _von_mangoldt(k, spf):
    p = spf[k]
    while k > 1 and k % p == 0:
        k //= p
    return math.log(p) if k == 1 else 0.0


def _bilinear(n, spf, lam, threshold, spec, deadline):
    lo = max(2, int(n ** spec.get("m_exp", 0.35)))
    hi = min(n // 2, 2 * lo)
    masses = [0.0, 0.0, 0.0]
    signed = [0.0, 0.0, 0.0]
    for m in range(lo, hi):
        if time.monotonic() > deadline:
            raise TimeoutError("research time limit exceeded")
        alpha = (lam[m] if spec.get("alpha", "mod3") == "liouville" else
                 (1 if m % 3 == 1 else -1 if m % 3 == 2 else 0)
                 if spec.get("alpha", "mod3") == "mod3" else 1)
        for k in range(max(2, n // (2 * m)), min(n // m, n) + 1):
            product = m * k
            if product > n:
                continue
            beta = lam[k] if spec.get("beta", "liouville") == "liouville" else 1
            sign = alpha * beta
            for i, weight in enumerate((_von_mangoldt(product, spf),
                                        1 + lam[product],
                                        _rough_weight(product, spf, lam, threshold))):
                masses[i] += weight
                signed[i] += weight * sign
    values = _weighted_values(masses, signed)
    return values, {"m_range": [lo, hi], "n_window": "N/(2m)<=n<=N/m",
                    "warning": "Lambda(mn) is sparse when m,n>1; same-prime powers are its only support"}


def _entropy(n, spf, lam, threshold, spec, deadline):
    h = spec.get("window", max(16, int(math.log(n) ** 2)))
    offset = spec.get("offset", 2)
    starts = [n // 4, n // 2, max(3, n - h - offset - 1)]
    columns = [[0.0] * 4 for _ in range(3)]
    effective_windows = []
    last_end = 0
    for start in starts:
        begin = max(3, start, last_end)
        end = min(n - offset, start + h)
        if begin >= end:
            continue
        effective_windows.append([begin, end])
        last_end = end
        for k in range(begin, end):
            if k % 16384 == 0 and time.monotonic() > deadline:
                raise TimeoutError("research time limit exceeded")
            pattern = (lam[k + 1] == 1) * 2 + (lam[k + offset] == 1)
            for counts, weight in zip(columns, _weights(k, spf, lam, threshold)):
                counts[pattern] += weight
    def information(counts):
        total = sum(counts)
        if not total:
            return None, 0.0
        probabilities = [c / total for c in counts]
        px = [probabilities[0] + probabilities[1], probabilities[2] + probabilities[3]]
        py = [probabilities[0] + probabilities[2], probabilities[1] + probabilities[3]]
        return sum(p * math.log2(p / (px[i // 2] * py[i % 2])) for i, p in enumerate(probabilities) if p), total
    values = [information(counts) for counts in columns]
    return values, {"window": h, "offset": offset, "window_starts": starts,
                    "effective_windows": effective_windows,
                    "metric": "empirical mutual information in bits of lambda(k+1),lambda(k+offset)"}


def _trend(rows, delta):
    points = [(math.log(math.log(row["N"])),
               math.log(abs(row["rough_controls"][str(delta)]["difference"])))
              for row in rows if row["rough_controls"][str(delta)]["difference"] not in (None, 0)]
    if len(points) < 2:
        return None
    xbar = sum(x for x, _ in points) / len(points)
    ybar = sum(y for _, y in points) / len(points)
    denominator = sum((x - xbar) ** 2 for x, _ in points)
    return sum((x - xbar) * (y - ybar) for x, y in points) / denominator if denominator else None


def run_probe(spec, sha, *, deadline=None):
    if spec.get("schema_version") != 2 or spec.get("mode") != "probe":
        raise ValueError("probe requires schema 2 and probe mode")
    probe = spec.get("probe_type")
    if probe not in PROBES:
        raise ValueError("unknown probe_type")
    if spec["proof_status"] != "numerical":
        raise ValueError("finite experiments must have numerical proof_status")
    values = spec["even_n"]
    if (not isinstance(values, list) or not 4 <= len(values) <= 32 or
            any(type(n) is not int or n < 100 or n > MAX_N or n % 2 for n in values) or
            values != sorted(set(values))):
        raise ValueError("probe requires four sorted distinct even N within bounds")
    deltas = spec.get("roughness_exp", list(DEFAULT_ROUGHNESS))
    if (not isinstance(deltas, list) or not 1 <= len(deltas) <= 8 or
            any(type(d) is not float or not math.isfinite(d) or
                not 0 < d < 0.5 for d in deltas) or
            len({str(d) for d in deltas}) != len(deltas)):
        raise ValueError("roughness_exp must contain 1..8 distinct finite exponents in (0,0.5)")
    option_fields = {"reflection_mobius": {"shift", "statistic", "small_prime_cutoff"},
                     "bilinear_type2": {"alpha", "beta", "m_exp"},
                     "short_interval_entropy": {"window", "offset"}}
    if any(key in spec for other, fields in option_fields.items()
           if other != probe for key in fields):
        raise ValueError("probe-specific option used for another probe_type")
    if probe == "bilinear_type2":
        exponent = spec.get("m_exp", 0.35)
        if (spec.get("alpha", "mod3") not in ("liouville", "one", "mod3") or
                spec.get("beta", "liouville") not in ("liouville", "one") or
                type(exponent) is not float or not math.isfinite(exponent) or
                not 0.25 <= exponent <= 0.5):
            raise ValueError("unsupported bilinear weights or range")
    elif probe == "short_interval_entropy":
        offset, window = spec.get("offset", 2), spec.get("window", 64)
        if (type(offset) is not int or not 2 <= offset <= 64 or
                type(window) is not int or not 16 <= window <= 100000):
            raise ValueError("invalid entropy window or offset")
    else:
        shift, cutoff = spec.get("shift", 0), spec.get("small_prime_cutoff", 3)
        if (type(shift) is not int or not -64 <= shift <= 64 or
                spec.get("statistic", "liouville") not in ("liouville", "small_factor") or
                type(cutoff) is not int or not 2 <= cutoff <= 100):
            raise ValueError("invalid reflection shift or statistic")
    if deadline is None:
        deadline = time.monotonic() + 120
    sieve_limit = max(values) + max(0, spec.get("shift", 0)) if probe == "reflection_mobius" else max(values)
    if sieve_limit > MAX_N:
        raise ValueError("shift would exceed the sieve N bound")
    spf, lam = arithmetic_tables(sieve_limit, deadline=deadline)
    engine = {"reflection_mobius": _reflection, "bilinear_type2": _bilinear,
              "short_interval_entropy": _entropy}[probe]
    rows = []
    for n in values:
        global_values, detail = engine(n, spf, lam, 0, spec, deadline)
        rough = {}
        for delta in deltas:
            threshold = int(n ** delta)
            values_at_z, _ = engine(n, spf, lam, threshold, spec, deadline)
            prime, mass = global_values[0]
            control, rough_mass = values_at_z[2]
            rough[str(delta)] = {"z": threshold, "mean": control, "mass": rough_mass,
                                 "difference": prime - control if prime is not None and control is not None else None}
        prime, prime_mass = global_values[0]
        global_mean, global_mass = global_values[1]
        rows.append({"N": n, "prime_mean": prime, "prime_mass": prime_mass,
                     "global_nu_plus_mean": global_mean, "global_nu_plus_mass": global_mass,
                     "rough_controls": rough, "detail": detail})
    trends = {str(delta): _trend(rows, delta) for delta in deltas}
    groups = {}
    if probe == "reflection_mobius":
        for residue in (0, 2, 4):
            samples = [r["prime_mean"] for r in rows if r["N"] % 6 == residue and r["prime_mean"] is not None]
            if samples:
                mean = sum(samples) / len(samples)
                groups[str(residue)] = {"count": len(samples), "mean": mean,
                                        "variance": sum((x - mean) ** 2 for x in samples) / len(samples)}
    # A deliberately conservative finite-data triage, never a proof claim.
    positive = all(trends[str(delta)] is not None and trends[str(delta)] > -0.1 and
                   all(row["rough_controls"][str(delta)]["mass"] >= 100 and
                       row["rough_controls"][str(delta)]["difference"] is not None and
                       abs(row["rough_controls"][str(delta)]["difference"]) >
                       5 / math.sqrt(row["rough_controls"][str(delta)]["mass"])
                       for row in rows[-3:]) and
                   len({row["rough_controls"][str(delta)]["difference"] > 0 for row in rows[-3:]}) == 1
                   for delta in deltas)
    return {"schema_version": 2, "candidate_id": spec["id"], "candidate_sha256": sha,
            "probe_type": probe, "rough_control_verdict": "candidate_positive" if positive else "negative_finding",
            "proof_status": "numerical", "target_task": spec["target_task"],
            "target_node": spec["target_node"], "statement": spec["statement"],
            "deduction": spec["deduction"], "required_saving": spec["required_saving"],
            "missing_inputs": spec["missing_inputs"], "roughness_exp": deltas,
            "trend_loglog_slope": trends, "rows": rows,
            "residue_mod_6_groups": groups,
            "scoring_rule": "all rough controls: last three scales have the same sign, each >5/sqrt(rough mass), mass>=100, loglog separation slope>-0.1; finite triage only"}


def catalog_payload(report, *, revision, lean_toolchain, mathlib_rev=None, report_path=None):
    """Export a Host-searchable snapshot; experimental entries never import."""
    if len(revision) != 40 or any(c not in "0123456789abcdef" for c in revision):
        raise ValueError("revision must be a lowercase 40-character Git SHA")
    if mathlib_rev is not None and (len(mathlib_rev) != 40 or
                                    any(c not in "0123456789abcdef" for c in mathlib_rev)):
        raise ValueError("mathlib_rev must be a lowercase 40-character Git SHA")
    if not lean_toolchain or len(lean_toolchain) > 128:
        raise ValueError("lean_toolchain is required")
    signature = (Path(__file__).resolve().parents[1] / "docs" / "research" /
                 "short2_finite_variance_transfer.signature").read_text(encoding="utf-8").strip()
    canonical = json.dumps(report, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode("utf-8")
    digest = hashlib.sha256(canonical).hexdigest()
    research_entry = {"kind": "research", "id": report["candidate_id"],
                      "title": "Prime vs Liouville parity-control diagnostic for Goldbach",
                      "summary": report["statement"], "status": "numerical",
                      "target_task": report["target_task"], "target_node": report["target_node"],
                      "deduction": report["deduction"], "required_saving": report["required_saving"],
                      "missing_inputs": report["missing_inputs"], "report_sha256": digest,
                      "tags": ["goldbach", "parity", "blue-linnik", "signed-correlation"]}
    if "probe_type" in report:
        research_entry.update(probe_type=report["probe_type"],
                              rough_control_verdict=report["rough_control_verdict"],
                              config_sha256=report["candidate_sha256"])
    if report_path is not None:
        path = Path(report_path)
        if path.is_absolute() or ".." in path.parts:
            raise ValueError("report_path must be relative to the repository")
        research_entry["report_path"] = path.as_posix()
    return {"schema_version": 1, "revision": revision,
            "source_repo": "https://github.com/ProofMesh-org/ProofMesh",
            "lean_toolchain": lean_toolchain, "mathlib_rev": mathlib_rev,
            "entries": [
                research_entry,
                {"kind": "kit", "id": "short2-finite-variance-transfer",
                 "stage": "finite_variance", "source_kind": "lean_checked_snapshot",
                 "summary": "Lean-checked finite variance reduction recorded in the Blue Linnik node snapshot; reference-only until its source module is indexed and importable.",
                 "symbols": ["short2_finite_variance_transfer"],
                 "checked_signature": signature,
                 "references": ["L-goldbach-blue-linnik-short-two-power-variance / short2_finite_variance_transfer / node version 1"]},
            ]}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path, nargs="?")
    parser.add_argument("--batch-dir", type=Path, help="run up to 32 JSON candidates from this directory")
    parser.add_argument("--out-dir", type=Path, help="write batch reports and compact index")
    parser.add_argument("--timeout", type=int, default=120, help="seconds per candidate, 1..600")
    parser.add_argument("--out", type=Path, help="write deterministic JSON report")
    parser.add_argument("--catalog-out", type=Path, help="write Host toolkit catalog JSON")
    parser.add_argument("--revision", help="pinned ProofMesh Git revision for the catalog")
    parser.add_argument("--lean-toolchain", help="pinned Lean toolchain for the catalog")
    parser.add_argument("--mathlib-rev", help="pinned Mathlib Git revision, if known")
    args = parser.parse_args(argv)
    if not 1 <= args.timeout <= 600:
        parser.error("timeout must be 1..600 seconds")
    if args.batch_dir:
        if (args.candidate or not args.out_dir or args.out or args.catalog_out or
                args.revision or args.lean_toolchain or args.mathlib_rev):
            parser.error("batch mode requires --batch-dir and --out-dir only")
        candidates = sorted(path for path in args.batch_dir.glob("*.json")
                            if not path.name.endswith(".report.json") and path.name != "index.json")
        if not candidates or len(candidates) > 32:
            parser.error("batch must contain 1..32 JSON candidates")
        args.out_dir.mkdir(parents=True, exist_ok=True)
        index = []
        for path in candidates:
            try:
                spec, sha = load_candidate(path)
                if spec["schema_version"] == 1:
                    continue
                report = run_probe(spec, sha, deadline=time.monotonic() + args.timeout)
                verdict = report["rough_control_verdict"]
                (args.out_dir / (path.stem + ".report.json")).write_text(
                    json.dumps(report, ensure_ascii=False, sort_keys=True, indent=2) + "\n", encoding="utf-8")
                index.append({"id": spec["id"], "probe_type": spec["probe_type"],
                              "rough_control_verdict": verdict, "config_sha256": sha,
                              "report": path.stem + ".report.json"})
            except (ValueError, TimeoutError) as error:
                index.append({"file": path.name, "error": str(error)})
        (args.out_dir / "index.json").write_text(json.dumps(index, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(json.dumps(index, ensure_ascii=False, indent=2))
        return
    if args.candidate is None:
        parser.error("candidate JSON required")
    report = run(args.candidate, deadline=time.monotonic() + args.timeout)
    rendered = json.dumps(report, ensure_ascii=False, indent=2, sort_keys=True) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(rendered, encoding="utf-8")
    else:
        print(rendered, end="")
    if args.catalog_out:
        catalog = catalog_payload(report, revision=args.revision or "",
                                  lean_toolchain=args.lean_toolchain,
                                  mathlib_rev=args.mathlib_rev,
                                  report_path=args.out if args.out and not args.out.is_absolute() else None)
        args.catalog_out.parent.mkdir(parents=True, exist_ok=True)
        args.catalog_out.write_text(json.dumps(catalog, ensure_ascii=False, indent=2,
                                               sort_keys=True) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
