"""A sua voz clonada no próprio PC, sem ElevenLabs, sem créditos e sem internet
(depois do primeiro uso, que baixa o modelo).

Usa o Chatterbox Multilingual (Resemble AI, licença MIT): ele imita a voz de
um trecho curto (~10 s) de gravação, sem treino. Roda no processador.

    # uma frase
    marketing/voz/.venv-local/Scripts/python.exe marketing/voz/voz_local.py "Oi, eu sou o Jarvis."

    # as frases do roteiro.json (as mesmas do vídeo), para comparar com o ElevenLabs
    marketing/voz/.venv-local/Scripts/python.exe marketing/voz/voz_local.py --roteiro

Cada frase é conferida: o Whisper (também local) ouve o áudio e, se faltou
ou saiu errada alguma palavra, a frase é refeita (até --tentativas vezes) e
fica a melhor. Nomes em inglês e siglas: ensine a pronúncia em pronuncia.json.
O resultado de cada frase fica em conferencia.txt, na pasta de saída.

Opções:
  --referencia ARQ   trecho da sua voz (wav). Padrão: marketing/out/voz/amostra/referencia-a.wav
  --emocao N         0.25 (calmo) … 0.5 (padrão) … 0.9 (animado)
  --cfg N            0.3 … 0.7 — mais baixo = fala mais solta e pausada; 0.5 padrão
  --temperatura N    0.6 … 1.0 — mais alto = entonação mais variada; 0.8 padrão
  --saida PASTA      padrão: marketing/out/voz/local/

Instalação (uma vez), num ambiente só dele para não mexer no Python do PC:
    python -m venv marketing/voz/.venv-local
    marketing/voz/.venv-local/Scripts/python.exe -m pip install torch==2.6.0 torchaudio==2.6.0 --index-url https://download.pytorch.org/whl/cpu
    marketing/voz/.venv-local/Scripts/python.exe -m pip install chatterbox-tts faster-whisper

A sua gravação fica em marketing/out/voz/amostra/ (fora do git — é a sua voz).
O Chatterbox põe uma marca d'água inaudível (Perth) em tudo que gera.
"""

import argparse
import difflib
import json
import re
import sys
import time
import unicodedata
import warnings
from pathlib import Path

warnings.filterwarnings("ignore")

HERE = Path(__file__).resolve().parent
OUT_ROOT = HERE.parent / "out" / "voz"
DEFAULT_REF = OUT_ROOT / "amostra" / "referencia-a.wav"
PRONUNCIA = HERE / "pronuncia.json"


# ── Pronúncia ───────────────────────────────────────────────────────────────

def pronunciations() -> dict[str, str]:
    if not PRONUNCIA.exists():
        return {}
    return {k: v for k, v in json.loads(PRONUNCIA.read_text(encoding="utf-8")).items() if not k.startswith("_")}


def names_in(text: str) -> list[str]:
    """Os nomes de pronuncia.json que aparecem no texto (para o Whisper saber ouvir)."""
    return [w for w in pronunciations() if re.search(rf"(?<!\w){re.escape(w)}(?!\w)", text, flags=re.IGNORECASE)]


def respell(text: str) -> str:
    """O texto como a voz deve ler (pronuncia.json): "Dawn FM" → "Dón éfi ém"."""
    table = pronunciations()
    # As mais longas primeiro ("Dawn FM" antes de "FM").
    for word in sorted(table, key=len, reverse=True):
        text = re.sub(rf"(?<!\w){re.escape(word)}(?!\w)", table[word], text, flags=re.IGNORECASE)
    return text


# ── Conferência (o Whisper ouve o que saiu) ─────────────────────────────────

# Jeitos de falar que o Whisper escreve por extenso.
SPOKEN = {"pro": "para o", "pra": "para", "ta": "esta", "to": "estou", "ce": "voce", "num": "nao"}


def words(text: str) -> list[str]:
    t = unicodedata.normalize("NFD", text.lower())
    t = "".join(c for c in t if unicodedata.category(c) != "Mn")
    t = re.sub(r"[^a-z0-9 ]+", " ", t.replace("-", ""))
    out = []
    for w in t.split():
        out += SPOKEN.get(w, w).split()
    return out


def check(expected: str, heard: str) -> tuple[float, list[str]]:
    """Quanto do texto foi falado (0–1) e as palavras que faltaram ou saíram
    erradas. Parecido conta como certo ("trelo" = "trello")."""
    exp, got = words(expected), words(heard)
    if not exp:
        return 1.0, []
    # Cada palavra ouvida vira a esperada mais parecida (o Whisper erra a grafia).
    fixed = []
    for g in got:
        best = max(exp, key=lambda e: difflib.SequenceMatcher(None, e, g).ratio())
        fixed.append(best if difflib.SequenceMatcher(None, best, g).ratio() >= 0.72 else g)
    sm = difflib.SequenceMatcher(None, exp, fixed, autojunk=False)
    hit = sum(b.size for b in sm.get_matching_blocks())
    missing = [w for tag, i1, i2, _, _ in sm.get_opcodes() if tag in ("delete", "replace") for w in exp[i1:i2]]
    return hit / len(exp), missing


def main() -> None:
    # The Windows console is not UTF-8 by default (accents, arrows).
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")
    ap = argparse.ArgumentParser(description="Fala com a sua voz, no próprio PC.")
    ap.add_argument("texto", nargs="?", help="o que falar")
    ap.add_argument("--roteiro", action="store_true", help="fala as frases do roteiro.json")
    ap.add_argument("--referencia", type=Path, default=DEFAULT_REF)
    ap.add_argument("--emocao", type=float, default=0.5)
    ap.add_argument("--cfg", type=float, default=0.5)
    ap.add_argument("--temperatura", type=float, default=0.8, help="0.6 (mais igual) … 0.8 (padrão) … 1.0 (mais variado)")
    ap.add_argument("--saida", type=Path, default=OUT_ROOT / "local")
    ap.add_argument("--tentativas", type=int, default=4, help="quantas vezes refazer uma frase com palavra faltando (padrão 4)")
    ap.add_argument("--sem-conferir", action="store_true", help="não ouve o resultado com o Whisper (mais rápido)")
    args = ap.parse_args()

    if args.roteiro:
        lines = [(l["id"], l["text"]) for l in json.loads((HERE / "roteiro.json").read_text(encoding="utf-8"))["lines"]]
    elif args.texto:
        lines = [("frase", args.texto)]
    else:
        ap.error("diga um texto ou use --roteiro")
    if not args.referencia.exists():
        raise SystemExit(f"Não achei a gravação de referência: {args.referencia}")

    import torch
    import torchaudio
    from chatterbox.mtl_tts import ChatterboxMultilingualTTS

    t0 = time.time()
    print("Carregando o modelo (na primeira vez ele é baixado, alguns GB)…", flush=True)
    model = ChatterboxMultilingualTTS.from_pretrained(device="cpu")
    ear = None
    if not args.sem_conferir:
        from faster_whisper import WhisperModel
        ear = WhisperModel("medium", device="cpu", compute_type="int8")
    print(f"Modelo pronto em {time.time() - t0:.0f} s.", flush=True)

    def hear(wav, text: str) -> str:
        import librosa
        audio = librosa.resample(wav.squeeze(0).numpy(), orig_sr=model.sr, target_sr=16000)
        # Só os nomes estrangeiros como dica (o texto inteiro faria o Whisper "ouvir" o que faltou).
        hints = ", ".join(names_in(text)) or None
        segs, _ = ear.transcribe(audio, language="pt", beam_size=5, hotwords=hints)
        return " ".join(s.text.strip() for s in segs)

    args.saida.mkdir(parents=True, exist_ok=True)
    pieces, report = [], []
    gap = torch.zeros(1, int(model.sr * 0.3))
    for i, (key, text) in enumerate(lines, 1):
        spoken = respell(text)
        t = time.time()
        best = None  # (nota, wav, ouvido, faltando, tentativa)
        tries = 0
        for take in range(1, max(1, args.tentativas) + 1):
            tries = take
            wav = model.generate(
                spoken,
                language_id="pt",
                audio_prompt_path=str(args.referencia),
                exaggeration=args.emocao,
                cfg_weight=args.cfg,
                temperature=args.temperatura,
            )
            if ear is None:
                best = (1.0, wav, "", [], take)
                break
            heard = hear(wav, text)
            # Certo se bate com o texto ou com o jeito de ler (pronuncia.json).
            score, missing = max(check(text, heard), check(spoken, heard), key=lambda r: r[0])
            if best is None or score > best[0]:
                best = (score, wav, heard, missing, take)
            if score >= 0.97:
                break
            print(f"      tentativa {take}: {score:.0%} — faltou/errou: {', '.join(missing) or '?'} (ouvi: {heard})", flush=True)
        score, wav, heard, missing, take = best
        took = time.time() - t
        secs = wav.shape[-1] / model.sr
        out = args.saida / f"{i:02d}-{key}.wav"
        torchaudio.save(str(out), wav, model.sr)
        pieces += [wav, gap]
        mark = "ok" if score >= 0.97 else f"{score:.0%}, faltou: {', '.join(missing)}"
        print(f"[{i}/{len(lines)}] {secs:4.1f} s de fala em {took:4.0f} s ({tries} tentativa{'s' if tries > 1 else ''}, {mark})  →  {out.name}   {text}", flush=True)
        report.append(f"{out.name}\n  texto:  {text}\n  lido:   {spoken}\n  ouvido: {heard}\n  nota:   {mark}\n")

    if len(lines) > 1:
        whole = args.saida / "tudo.wav"
        torchaudio.save(str(whole), torch.cat(pieces, dim=-1), model.sr)
        print(f"Tudo junto: {whole}")
    if ear is not None:
        (args.saida / "conferencia.txt").write_text("\n".join(report), encoding="utf-8")


if __name__ == "__main__":
    main()
