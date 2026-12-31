"""Build a standalone Russian diagnostic report from the offline engine output."""
from collections import Counter
import argparse
from html import escape
import json
from pathlib import Path
from uuid import UUID

KINDS = {
    "matched": "Совпало", "count": "Число существ", "identity": "Состав стола",
    "stats": "Статы или щит", "order": "Кто атакует", "target_rule": "Выбор цели",
    "target_missing": "Цель неизвестна", "outcome": "Исход", "trial_limit": "Лимит",
    "ended_early": "Ранний конец", "extra_attack": "Лишняя атака",
}
RESULTS = ["Победа", "Поражение", "Ничья"]
GROUPS = {"auto": "Механизм предков", "secret": "Известный секрет",
          "death": "Тухлопуз или репликатор", "sigil": "Печать древнего бога"}


def opening_groups(folder):
    groups = {}
    with (folder / "combats.jsonl").open(encoding="utf8") as source:
        for line in source:
            combat = json.loads(line)
            active = [card for _, card, tags in combat["entities"] if tags.get("ZONE") == "SECRET"]
            labels = []
            if any(card.startswith("TB_Bacon_Secrets_") for card in active):
                labels.append("secret")
            if "BG_OldGod" in active:
                labels.append("sigil")
            groups[combat["match_id"], combat["turn"]] = labels
    return groups


def load(folder, name):
    with (folder / name).open(encoding="utf8") as f:
        return [json.loads(line) for line in f]


def summary(rows):
    total = len(rows)
    correct = sum(r["actual"] == r["favorite"] for r in rows)
    brier = sum(r["brier"] for r in rows) / total
    return (correct, f"{brier:.6f}",
            sum(r["trace"] == "matched" for r in rows),
            sum(r["p_actual"] == 0 for r in rows))


def render(folder, catalog):
    cards = json.loads(catalog.read_text(encoding="utf8"))
    metadata = json.loads((folder / "import.json").read_text(encoding="utf8"))
    links = {}
    if (folder / "sample.json").exists():
        for item in json.loads((folder / "sample.json").read_text(encoding="utf8")):
            links[item["replay_sha256"][:16]] = str(UUID(item["review_id"]))
    base = load(folder, "analysis.jsonl")
    previous = load(folder, "baseline.jsonl") if (folder / "baseline.jsonl").exists() else []
    def key(row):
        return row["match_id"], row["turn"], row["actual"]
    old = {key(row): row for row in previous}
    if previous and (len(old) != len(previous) or len(base) != len(old)
                     or set(old) != {key(a) for a in base}):
        raise ValueError("Baseline is from a different sample or has different labels")
    scored = [a for a in base if a.get("brier") is not None]
    if not scored:
        raise ValueError("No confirmed fights")
    counts = Counter(a["trace"] for a in scored)
    groups = opening_groups(folder)
    for row in scored:
        labels = groups[row["match_id"], row["turn"]]
        board = [card for side in row["cards"] for _, card in side if card]
        if any(card.startswith("BG_TTN_401") for card in board):
            labels.append("auto")
        if any(card.startswith(("BG34_Giant_590", "BG25_HERO_100_Buddy", "BG37_515")) for card in board):
            labels.append("death")
    group_filters = "".join(f'<option value="{tag}">{name}</option>' for tag, name in GROUPS.items())
    totals = []
    common = [r for r in scored if old.get(key(r), {}).get("brier") is not None]

    def add_total(title, rows):
        correct, *stats = summary(rows)
        totals.append((title, f"{correct} / {len(rows)} · {100*correct/len(rows):.2f}%", *stats))

    if common:
        add_total("До · общие бои", [old[key(r)] for r in common])
        add_total("После · общие бои", common)
        add_total("До · все бои", [a for a in previous if a.get("brier") is not None])
    add_total("После · все бои", scored)
    breakdown = []
    for tag, name in GROUPS.items():
        rows = [r for r in common if tag in groups[r["match_id"], r["turn"]]]
        if not rows:
            continue
        before, after = summary([old[key(r)] for r in rows]), summary(rows)
        breakdown.append(f"<tr><td>{name}</td><td>{len(rows)}</td><td>{before[0]} → {after[0]}</td>"
                         f"<td>{before[3]} → {after[3]}</td><td>{before[2]} → {after[2]}</td></tr>")
    details = ""
    if breakdown:
        details = f"""<details style="max-width:none;overflow:auto"><summary>По механикам · до и после</summary>
<table><thead><tr><th>На старте</th><th>Общие бои</th><th>Угадан исход</th><th>Ноль симуляций</th><th>Повтор совпал</th></tr></thead>
<tbody>{''.join(breakdown)}</tbody></table>
<p>Один бой может попасть в несколько групп. Сравниваются две версии целиком, влияние отдельной правки здесь не измеряется.</p></details>"""
    table = "".join("<tr>" + "".join(f"<td>{v}</td>" for v in row) + "</tr>" for row in totals)
    filters = "".join(f'<option value="{key}">{label} · {counts[key]}</option>'
                      for key, label in KINDS.items() if counts[key])
    names = cards.get("ru", {})

    def label(key):
        if not key:
            return "—"
        name = (names.get(key, {}).get("name") or cards.get("ru_names", {}).get(key)
                or cards["faces"].get(key, {}).get("name") or cards.get("names", {}).get(key))
        return escape(f"{name} ({key})" if name else key)

    def odds(r):
        win, loss, tie = r["outcomes"]
        total = win + loss + tie
        return " / ".join(f"{100 * n / total:.2f}".rstrip("0").rstrip(".")
                          for n in (win, tie, loss))

    body = []
    for i in sorted(range(len(scored)), key=lambda i: scored[i]["p_actual"]):
        a = scored[i]
        b = old.get(key(a))
        match = a["match_id"]
        link = escape(match[:8])
        if match in links:
            link = f'<a href="https://replays.firestoneapp.com/?reviewId={links[match]}" target="_blank" rel="noreferrer">{link} ↗</a>'
        before = odds(b) if b and b.get("brier") is not None else "—"
        change = bool(b and b.get("outcomes") != a["outcomes"])
        kind = a["trace"]
        step = a["matched_attacks"]
        effects = ", ".join(label(k) for k in a["triggers"] or [])
        if kind == "matched":
            effects = ""
        description = KINDS[kind]
        if kind != "matched":
            description += f" · после {step}" if step else " · до первой атаки"
        diff = a["difference"]
        if kind == "stats":
            side, pos, left, right = diff
            def stats(u):
                return f"{u[0]}/{u[1]}" + (" со щитом" if u[2] else "")
            description += f'<small>{"Игрок" if not side else "Враг"}, место {pos+1} · {stats(left)} → {stats(right)}</small>'
        elif kind == "count":
            description += f'<small>{"Игрок" if not diff[0] else "Враг"} · {diff[1]} → {diff[2]}</small>'
        boards = "<br>".join(" · ".join(label(k) for _, k in row) for row in a["cards"])
        p = a["p_actual"]
        tags = " ".join(groups[match, a["turn"]])
        was_zero = bool(b and b.get("p_actual") == 0)
        body.append(f"""<tr data-kind="{kind}" data-zero="{int(p==0)}" data-before="{int(was_zero)}" data-change="{int(change)}" data-tags="{tags}">
<td>{link}<small>Ход {a['turn']}</small></td>
<td>{RESULTS[a['actual']]}<small>{'0% → ' if was_zero else ''}{p:.2%}</small></td><td>{before}</td><td>{odds(a)}</td>
<td>{description}<details><summary>Оба стола</summary>{boards}</details></td><td>{effects or '—'}</td></tr>""")
    games = metadata["games"]
    cohort = "Контрольная выборка" if folder.name.endswith("-holdout") else "Основная выборка"
    return f"""<!DOCTYPE html><html lang="ru"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>{cohort} · Разбор боёв · 258741</title>
<style>
*{{box-sizing:border-box}}body{{margin:0 auto;padding:3vw;max-width:1480px;background:#0e1120;color:#eef1fd;font:15px/1.5 Segoe UI,sans-serif}}
h1{{font-size:clamp(24px,3vw,40px);margin:6px 0}}b,summary{{color:#edc17b}}a{{color:#69e3cd;text-decoration:none}}
p,small{{color:#b5bfd9}}small{{display:block}}table{{width:100%;border-collapse:collapse;background:#151b30;font-variant-numeric:tabular-nums}}
th,td{{padding:11px;text-align:left;vertical-align:top;border-bottom:1px solid #313a54}}th{{background:#222b45;color:#d7def4}}
tr[data-zero="1"] td:nth-child(2) small{{color:#ff988e}}tr:hover{{background:#1c2540}}
summary{{cursor:pointer}}details{{font-size:13px;max-width:380px}}select,input{{color:inherit;background:#1c2540;border:1px solid #435071;padding:9px;border-radius:7px}}
section{{display:flex;align-items:center;flex-wrap:wrap;gap:14px;margin:18px 0}}.wrap{{overflow:auto;max-height:69vh}}.wrap th{{position:sticky;top:0}}
.wrap td:nth-child(-n+4){{white-space:nowrap}}td:last-child{{max-width:350px;overflow-wrap:anywhere}}
</style><body><b>ПОЛЯ СРАЖЕНИЙ　 /　 37.2.2　 /　 {games} МАТЧЕЙ</b>
<h1>{cohort} · Разбор боёв</h1>
<p>Из {metadata['phases']} фаз в оценку вошло {len(scored)} боёв. На каждый прогноз пришлось 10 000 симуляций.
Выборка отобранных игр подходит для поиска ошибок. Её результаты нельзя переносить на всех игроков.</p>
<div style="overflow:auto"><table><thead><tr><th>Расчёт</th><th>Угадан исход</th><th>Брайер ↓</th><th>Повтор совпал</th><th>Исход с нулём симуляций</th></tr></thead><tbody>{table}</tbody></table></div>
<p>Прогноз зафиксирован до выбора первой цели. Общие бои позволяют сравнить обе версии на одних и тех же исходах. Чем ниже оценка Брайера, тем точнее вероятности на этой выборке.</p>
{details}
<p>При отдельном повторе движок следует записанным целям.
Сравниваются порядок атак, состав, атака, здоровье, щиты и итог. Другой случайный эффект тоже может дать расхождение.
Эффекты в последнем столбце помогают найти причину, но сами по себе её не доказывают.</p>
<section><select id="kind"><option value="">Все повторы</option>{filters}</select>
<select id="group"><option value="">Все механики</option>{group_filters}</select>
<label><input id="before" type="checkbox"> Было 0 из 10 000</label>
<label><input id="zero" type="checkbox"> Сейчас 0 из 10 000</label>
<label><input id="change" type="checkbox"> Изменился прогноз</label>
<input type="search" id="search" placeholder="Карта или матч"><b id="num"></b></section>
<div class="wrap"><table><thead><tr><th>Матч</th><th>Факт и шанс</th><th>До %</th><th>После %</th><th>Модель → запись</th><th>Сработало перед расхождением</th></tr></thead>
<tbody id="cases">{''.join(body)}</tbody></table></div>
<p>Для каждой версии указаны шансы победы, ничьей и поражения в процентах. Прочерк означает, что старый прогноз недоступен. Округление может скрыть небольшие изменения.</p>
<script>
const el=id=>document.getElementById(id), rows=Array.from(el('cases').rows);
function filterRows(){{
 let n=0, q=el('search').value.toLowerCase().trim();
 for(const r of rows){{
 const d=r.dataset;
 r.hidden=(el('kind').value && d.kind!==el('kind').value)||(el('zero').checked && d.zero==='0')||
 (el('before').checked && d.before==='0')||
 (el('group').value && !d.tags.split(' ').includes(el('group').value))||
 (el('change').checked && d.change==='0')||!r.textContent.toLowerCase().includes(q);
 if(!r.hidden)n++;
 }}
 el('num').textContent=n+' из '+rows.length;
}}
document.addEventListener('input',filterRows);filterRows();
</script></body></html>"""


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, nargs="?", default=Path("target/replays-258741"))
    parser.add_argument("--catalog", type=Path, default=Path("target/release/bg-names-258741.json"))
    args = parser.parse_args()
    (args.folder / "report.html").write_text(render(args.folder, args.catalog), encoding="utf8")
