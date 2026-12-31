"""Compare disjoint BG replay samples and inspect every unobserved result."""
import argparse
from collections import Counter
from html import escape
import json
from pathlib import Path
from uuid import UUID

from report_bg_replays import KINDS, RESULTS


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def records(path):
    with path.open(encoding="utf8") as f:
        for line in f:
            yield json.loads(line)


def key(r):
    return f"{r['match_id']}/{r['turn']}"


def cohort(folders, seen):
    scored, count, games, skipped = [], Counter(), {}, Counter()
    for folder in folders:
        data = read(folder / "sample.json")
        meta = read(folder / "import.json")
        if len(data) != meta["games"]:
            raise ValueError("Incomplete import")
        count.update(meta)
        ids = set()
        for item in data:
            sha = item["replay_sha256"][:16]
            ident = str(UUID(item["review_id"]))
            keys = {sha, ident, str(item["played_at_ms"])}
            if keys & seen:
                raise ValueError("Overlapping samples")
            seen.update(keys)
            if item["build"] != 258741 or item["patch"] != "37.2.2":
                raise ValueError("Incompatible sample")
            games[sha] = ident
            ids.add(sha)
        unique = set()
        for r in records(folder / "analysis.jsonl"):
            if r["match_id"] not in ids or key(r) in unique:
                raise ValueError("Missing manifest entry or duplicate fight")
            unique.add(key(r))
            if r.get("brier") is None:
                skipped[r.get("skip", r.get("trace"))] += 1
                continue
            if sum(r["outcomes"]) != 10_000 or r["outcomes"][r["actual"]] / 10_000 != r["p_actual"]:
                raise ValueError("Unexpected trial count or inconsistent probabilities")
            scored.append(r)
        if len(unique) + meta.get("interrupted", 0) + meta.get("no minion attacks", 0) != meta["phases"]:
            raise ValueError("Missing phases")
    return games, scored, count, skipped


def summary(group):
    n = len(group)
    if not n:
        return "<td colspan='5'>—</td>"
    accurate = sum(r["favorite"] == r["actual"] for r in group)
    brier = sum(r["brier"] for r in group) / n
    exact = sum(r["trace"] == "matched" for r in group)
    zero = sum(r["p_actual"] == 0 for r in group)
    return (f"<td>{n}</td><td>{accurate} · {accurate/n:.2%}</td><td>{brier:.5f}</td>"
            f"<td>{exact} · {exact/n:.2%}</td><td>{zero} · {zero/n:.2%}</td>")


def render(old, new, labels, extra, names):
    a, b = old[1], new[1]
    zeros = [r for r in b if r["p_actual"] == 0]
    if extra and set(extra) != {key(r) for r in zeros}:
        raise ValueError("Diagnostic rerun has different fights")
    if labels and set(labels) != {key(r) for r in zeros}:
        raise ValueError("Case notes do not match")
    table = []
    for title, low, high in (("Все", 0, float("inf")), ("1–4", 1, 4), ("5–8", 5, 8),
                             ("9–12", 9, 12), ("13+", 13, float("inf"))):
        for title2, sample in (("Прежние", old), ("Новые", new)):
            subset = [r for r in sample[1] if low <= r["turn"] <= high]
            table.append(f"<tr><td>{title}</td><td>{title2} {len(sample[0])}</td>{summary(subset)}</tr>")
    cases, groups = [], Counter()
    for number, r in enumerate(zeros, 1):
        code = key(r)
        group, note = labels.get(code, (KINDS[r['trace']], ""))
        groups[group] += 1
        match = r["match_id"]
        url = "https://replays.firestoneapp.com/?reviewId=" + new[0][match]
        outcome = r["actual"]
        win, loss, tie = r["outcomes"]
        diagnostic = extra.get(code)
        retry = ""
        if diagnostic:
            if any(diagnostic[k] != r[k] for k in ("actual", "cards", "attacks")):
                raise ValueError("Changed fight in diagnostic rerun")
            if diagnostic.get("outcomes"):
                hits = diagnostic["outcomes"][outcome]
                n = sum(diagnostic["outcomes"])
                if n != 200_000:
                    raise ValueError("Unexpected diagnostic trial count")
                retry = f"{hits} из {n:,}".replace(",", " ")
            else:
                retry = "Лимит симуляции"
            retry = " · Повторный прогон　" + retry
        boards = "".join("<p><strong>" + side + "</strong>　" +
                         " · ".join(escape(names.get(k, k) or "—") for _, k in row) + "</p>"
                         for side, row in zip(("Игрок", "Враг"), r["cards"]))
        triggers = " · ".join(escape(names.get(k, k)) for k in r.get("triggers") or []) or "—"
        cases.append(f"""<article data-group="{escape(group)}">
<div class="line"><b>#{number}　{escape(group)}</b><a target="_blank" rel="noreferrer" href="{url}">{match[:8]} ↗</a> Ход {r['turn']}</div>
<p class="fact">{RESULTS[outcome]}　<span>П / Н / Пор.　{win/100:g}%　{tie/100:g}%　{loss/100:g}%</span></p>
<p>{escape(note)}</p>
<small>{KINDS[r["trace"]]} · Совпало атак {r['matched_attacks']} из {r['attacks']}{retry}</small>
<details><summary>Составы и эффекты</summary>{boards}<p><strong>Последние эффекты</strong>　{triggers}</p></details></article>""")
    options = "".join(f'<option value="{escape(k)}">{escape(k)} · {v}</option>' for k, v in groups.most_common())
    sample_info = []
    reasons = {"simulation_limit": "лимит симуляции", "unconfirmed": "исход не подтверждён",
               "incomplete_opening": "неполные данные начала боя"}
    for games, sample, counts, skipped in (old, new):
        w, l, t = (sum(r["actual"] == j for r in sample) for j in range(3))
        other = "".join(f", {escape(reasons.get(k, str(k)))} — {v}" for k, v in skipped.items())
        sample_info.append(f"<p><b>{len(games)} матчей</b>　{w} побед · {t} ничьих · {l} поражений. "
                           f"Из {counts['phases']} фаз прервано {counts['interrupted']}, без атак существ — {counts['no minion attacks']}"
                           f"{other}. Если всегда выбирать победу, точность составит {w/len(sample):.2%}.</p>")
    total_error = sum(r["brier"] for r in b)
    impact = ""
    if zeros and total_error:
        impact = (f"Такие случаи встретились в {len({r['match_id'] for r in zeros})} матчах. "
                  f"В {sum(max(r['outcomes']) == 10_000 for r in zeros)} боях все попытки дали один и тот же неверный исход. "
                  f"Доля всех нулевых случаев в суммарной ошибке по Брайеру — {sum(r['brier'] for r in zeros)/total_error:.2%}.")
    if extra:
        absent = sum(r["outcomes"][r["actual"]] == 0 for r in extra.values() if r.get("outcomes"))
        impact += (f" При повторе с другим начальным значением генератора реальный исход не встретился в {absent} боях "
                   "за 200 000 попыток на бой. Эти попытки не входят в таблицу. Ноль наблюдений не доказывает невозможность исхода.")
    return f"""<!doctype html><html lang="ru"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Проверка прогнозов · Поля сражений</title>
<style>
*{{box-sizing:border-box}}body{{background:#0d1222;color:#eff3fc;font:16px/1.5 "Segoe UI",sans-serif;margin:auto;padding:30px 4vw 65px;max-width:1220px}}
h1,h2{{line-height:1.15;margin:18px 0 12px}}h1{{font-size:clamp(30px,4vw,48px)}}b,summary{{color:#efc580}}a,.fact{{color:#67e6ca}}small,span,.muted{{color:#bcc7dc}}
div.scroll{{overflow-x:auto}}table{{min-width:810px;width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums}}
th,td{{text-align:right;padding:10px 12px}}th:first-child,td:first-child,th:nth-child(2),td:nth-child(2){{text-align:left}}
th,article,select{{background:#19233c}}tbody tr:nth-child(2n){{color:#84ead8;border-bottom:1px solid #354563}}
tbody tr:nth-child(-n+2){{font-weight:650;background:#212e4a}}article{{border:1px solid #344263;border-radius:12px;padding:18px;margin:15px 0}}
.line{{display:flex;align-items:baseline;gap:16px;flex-wrap:wrap}}.line b{{margin-right:auto}}h2{{margin-top:36px}}
summary,select{{cursor:pointer}}details{{margin-top:12px;font-size:14px}}p{{margin:9px 0}}select{{padding:10px 12px;color:inherit;border-radius:7px;max-width:100%}}
</style><body><b>ПОЛЯ СРАЖЕНИЙ　 /　 37.2.2　 /　 FIRESTONE PERFECT GAMES</b>
<h1>Прогнозы на новых матчах</h1>
<p>Одна версия движка, по 10 000 симуляций до выбора первой цели. Прежние матчи участвовали в исправлении ошибок. Новые отобраны отдельно до расчёта прогнозов. В архиве преобладают победы, поэтому оценки относятся к этой выборке.</p>
<div class="scroll"><table><thead><tr><th>Ходы</th><th>Матчи</th><th>Бои</th><th>Угадан исход</th><th>Брайер ↓</th><th>Повтор совпал</th><th>Ноль из 10 000</th></tr></thead>
<tbody>{''.join(table)}</tbody></table></div>
<p class="muted">Чем меньше оценка Брайера, тем ближе прогноз вероятностей к результатам. Повтор сверяет записанные цели, атакующих, состав, характеристики, щиты и итог. Даже при правильном прогнозе случайные эффекты могут разойтись.</p>
{''.join(sample_info)}
<h2>Исход не встретился ни разу · {len(zeros)} боёв</h2>
<p>Ноль означает отсутствие фактического результата в 10 000 попыток до округления. {impact}</p>
<p class="muted">Группы указывают основное наблюдаемое расхождение. В одном бою возможны несколько причин. В составе показаны карты на момент первой атаки. Ссылки открывают публичную запись.</p>
<div class="line"><select id="filter" aria-label="Группа расхождений"><option value="">Все группы</option>{options}</select><span id="total"></span></div>
{''.join(cases)}
<script>
const picker=document.querySelector('select'), cards=[...document.querySelectorAll('article')];
function update() {{
 let n=0;
 for(const card of cards) {{
  card.hidden=!!picker.value && card.dataset.group!==picker.value;
  if(!card.hidden)n++;
 }}
 document.getElementById('total').textContent=n+' из '+cards.length;
}}
picker.addEventListener('change',update);update();
</script></body></html>"""


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("validation", type=Path)
    parser.add_argument("--reference", nargs="+", required=True, type=Path)
    parser.add_argument("--cards", type=Path)
    args = parser.parse_args()
    root = args.validation
    seen = set()
    old = cohort(args.reference, seen)
    new = cohort([root], seen)
    notes = root / "cases.json"
    extra = {}
    for batch in sorted((root / "rerolls").glob("*/")):
        # Older diagnostic builds wrote analysis.jsonl. Prefer the separate
        # file so a standard forecast can coexist in the same directory.
        path = batch / "reroll.jsonl"
        if not path.exists():
            path = batch / "analysis.jsonl"
        if path.exists():
            for record in records(path):
                if key(record) in extra:
                    raise ValueError("Duplicate diagnostic fight")
                extra[key(record)] = record
    names = {r["id"]: r["name"] for r in read(args.cards) if r.get("name")} if args.cards else {}
    report = render(old, new, read(notes) if notes.exists() else {}, extra, names)
    (root / "comparison.html").write_text(report, encoding="utf8")
