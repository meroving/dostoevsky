#!/usr/bin/env python3
"""The README's shots in another of the app's languages (dsky-2mf9), for scripts/shoot_readme.sh:
scripts/readme/<lang>/ holds the sample, the book, the journal and the Crime and Punishment book
in that language, and l10n.json the folder names and the text the shot scripts select or type.

    localize.py text <lang> < shot.jsonl > shot.jsonl   the script with its text in <lang>
    localize.py name <lang> <name>                      a folder or file name in <lang>
    localize.py journal <lang> <src> <dst>              N.md → the date N days ago, headed in <lang>
"""
import datetime, json, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent

# The Mac's long date (dates.rs, template EEEEdMMMMy) in each language, from CLDR.
WEEKDAYS = {
    "de": "Montag Dienstag Mittwoch Donnerstag Freitag Samstag Sonntag",
    "es": "lunes martes miércoles jueves viernes sábado domingo",
    "fr": "lundi mardi mercredi jeudi vendredi samedi dimanche",
    "it": "lunedì martedì mercoledì giovedì venerdì sabato domenica",
    "pt-BR": "segunda-feira terça-feira quarta-feira quinta-feira sexta-feira sábado domingo",
    "ru": "понедельник вторник среда четверг пятница суббота воскресенье",
}
MONTHS = {
    "de": "Januar Februar März April Mai Juni Juli August September Oktober November Dezember",
    "es": "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre",
    "fr": "janvier février mars avril mai juin juillet août septembre octobre novembre décembre",
    "it": "gennaio febbraio marzo aprile maggio giugno luglio agosto settembre ottobre novembre dicembre",
    "pt-BR": "janeiro fevereiro março abril maio junho julho agosto setembro outubro novembro dezembro",
    "ru": "января февраля марта апреля мая июня июля августа сентября октября ноября декабря",
}
LONG = {
    "de": "{w}, {d}. {m} {y}",
    "es": "{w}, {d} de {m} de {y}",
    "fr": "{w} {d} {m} {y}",
    "it": "{w} {d} {m} {y}",
    "pt-BR": "{w}, {d} de {m} de {y}",
    "ru": "{w}, {d} {m} {y} г.",
}


def table(lang):
    p = HERE / lang / "l10n.json"
    return json.loads(p.read_text()) if p.exists() else {"names": {}, "text": {}}


def swap(v, text):
    if isinstance(v, str):
        return text.get(v, v)
    if isinstance(v, list):
        return [swap(x, text) for x in v]
    if isinstance(v, dict):
        return {k: swap(x, text) for k, x in v.items()}
    return v


def long_date(lang, day):
    if lang not in LONG:
        return f"{day:%A}, {day:%B} {day.day}, {day.year}"
    w, m = WEEKDAYS[lang].split()[day.weekday()], MONTHS[lang].split()[day.month - 1]
    return LONG[lang].format(w=w, d=day.day, m=m, y=day.year)


def main(cmd, lang, *rest):
    if cmd == "text":
        text = table(lang)["text"]
        for line in sys.stdin:
            s = line.strip()
            if not s or s.startswith("//"):
                sys.stdout.write(line)
            else:
                print(json.dumps(swap(json.loads(s), text), ensure_ascii=False))
    elif cmd == "name":
        print(table(lang)["names"].get(rest[0], rest[0]))
    elif cmd == "journal":
        src, dst = Path(rest[0]), Path(rest[1])
        today = datetime.date.today()
        for f in sorted(src.glob("[0-9]*.md")):
            day = today - datetime.timedelta(days=int(f.stem))
            (dst / f"{day:%Y-%m-%d}.md").write_text(f.read_text().replace("{date}", long_date(lang, day)))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(*sys.argv[1:])
