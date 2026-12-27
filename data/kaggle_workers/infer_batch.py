"""Batch inference script for Kaggle (1×T4 / 2×T4) or Colab T4.

Processes staged ``.md`` files using either:
- ``vLLM`` with ``Qwen/Qwen3-14B-AWQ`` (or ``Qwen/Qwen3-32B-AWQ`` on 2×T4) + LoRA
  adapter + n-gram prompt-lookup speculative decoding, OR
- ``transformers`` + ``peft`` + ``bitsandbytes`` 4-bit NF4 (zero-setup fallback
  on default Kaggle images).

Writes each processed file incrementally to ``/kaggle/working/out_md/`` so partial
results survive timeouts, and applies ``मूलम्`` masking + merger-veto + no-silent-edit
post-guards on every chunk.
"""
from __future__ import annotations

import argparse
import difflib
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path


from html.parser import HTMLParser


class _MulamSpanFinder(HTMLParser):
  """Stdlib HTMLParser fallback when running standalone on Kaggle without doc_curation."""

  def __init__(self, text: str):
    super().__init__(convert_charrefs=False)
    self.text = text
    self.line_starts = [0]
    for line in text.splitlines(keepends=True):
      self.line_starts.append(self.line_starts[-1] + len(line))
    self.depth = 0
    self.start_idx = None
    self.in_summary = False
    self.summary_buf: list[str] = []
    self.summary_text = None
    self.spans: list[tuple[int, int]] = []

  def _pos(self) -> int:
    ln, col = self.getpos()
    return self.line_starts[ln - 1] + col

  def handle_starttag(self, tag, attrs):
    t = tag.lower()
    if t == "details":
      if self.depth == 0:
        self.start_idx = self._pos()
        self.summary_text = None
      self.depth += 1
    elif t == "summary" and self.depth == 1 and self.summary_text is None:
      self.in_summary = True
      self.summary_buf = []

  def handle_data(self, data):
    if self.in_summary:
      self.summary_buf.append(data)

  def handle_endtag(self, tag):
    t = tag.lower()
    if t == "summary" and self.in_summary:
      self.in_summary = False
      self.summary_text = "".join(self.summary_buf).strip()
    elif t == "details" and self.depth > 0:
      self.depth -= 1
      if self.depth == 0 and self.start_idx is not None:
        end_pos = self.text.find(">", self._pos())
        if end_pos != -1 and (self.summary_text or "").startswith("मूलम्"):
          self.spans.append((self.start_idx, end_pos + 1))
        self.start_idx = None


_FRONTMATTER_RE = re.compile(r"^(\+\+\+\n.*?\n\+\+\+\n+|---\n.*?\n---\n+)", flags=re.DOTALL)


def mask_mulam(text: str) -> tuple[str, dict[str, str]]:
  try:
    from md_curation.content_processor.details.common import replace_detail_blocks
    masks: dict[str, str] = {}

    def _r(block):
      k = f"<<MULAM_{len(masks):04d}>>"
      masks[k] = block.raw
      return k

    return replace_detail_blocks(
      text,
      _r,
      title_pattern=r"(?s)मूलम्.*",
      skip_js_includes=False,
      recursive=False,
    ), masks
  except ImportError:
    finder = _MulamSpanFinder(text)
    finder.feed(text)
    finder.close()
    masks = {}
    out, pos = [], 0
    for s, e in finder.spans:
      out.append(text[pos:s])
      k = f"<<MULAM_{len(masks):04d}>>"
      masks[k] = text[s:e]
      out.append(k)
      pos = e
    out.append(text[pos:])
    return "".join(out), masks


def restore_mulam(text: str, masks: dict[str, str]) -> str:
  for k, v in masks.items():
    text = text.replace(k, v)
  return text


def split_chunks(body: str, max_chars: int = 2400) -> list[str]:
  raw_paras = [p.strip() for p in re.split(r"\n\s*\n+", body.strip()) if p.strip()]
  # Split any oversized single-newline paragraph (e.g. 18KB single-block OCR) cleanly
  paras: list[str] = []
  for p in raw_paras:
    if len(p) <= max_chars:
      paras.append(p)
      continue
    cur_l, cur_ll = [], 0
    for ln in p.splitlines():
      ln_s = ln.rstrip()
      if len(ln_s) > max_chars:
        # Word-split single huge lines
        words = ln_s.split(" ")
        wbuf, wlen = [], 0
        for w in words:
          if wbuf and wlen + 1 + len(w) > max_chars:
            if cur_l:
              paras.append("\n".join(cur_l))
              cur_l, cur_ll = [], 0
            paras.append(" ".join(wbuf))
            wbuf, wlen = [w], len(w)
          else:
            wbuf.append(w)
            wlen += len(w) + 1
        if wbuf:
          ln_s = " ".join(wbuf)
        else:
          continue
      if cur_l and cur_ll + 1 + len(ln_s) > max_chars:
        paras.append("\n".join(cur_l))
        cur_l, cur_ll = [ln_s], len(ln_s)
      else:
        cur_l.append(ln_s)
        cur_ll += len(ln_s) + 1
    if cur_l:
      paras.append("\n".join(cur_l))

  chunks, cur, cur_len = [], [], 0
  for p in paras:
    if cur and cur_len + 2 + len(p) > max_chars:
      chunks.append("\n\n".join(cur))
      cur, cur_len = [p], len(p)
    else:
      cur.append(p)
      cur_len += len(p) + 2
  if cur:
    tail = "\n\n".join(cur)
    if chunks and len(tail) < 300 and len(chunks[-1]) + 2 + len(tail) <= max_chars + 350:
      chunks[-1] = chunks[-1] + "\n\n" + tail
    else:
      chunks.append(tail)
  return chunks


def build_prompt_from_cfg(cfg: dict) -> str:
  clause_nl = bool(cfg.get("clause_newlines", True))
  sug = bool(cfg.get("suggest_corrections", True))
  extra = str(cfg.get("extra_instructions", "")).strip()
  flow = (
    "### Sentence & Syntactic Phrase / Clause Line Breaks\n"
    "- **Sentence breaks within a paragraph:** End each prose sentence (`।`, `॥`, `?`, `!`, `;`) with two trailing spaces and a newline (`  ` soft break); use blank lines (`\\n\\n`) only between paragraphs, blockquotes (`>`), or blocks. Insert an omitted `।` + soft break when syntax clearly shows two disjoint sentences or commentary glosses fused without punctuation.\n"
    "- **Intra-sentence phrase/clause breaks:** Separate distinct syntactic clauses onto lines ended with two trailing spaces (`  `): `-त्वा`/`-य` absolutives, `-त्वात्`/`-आत्` causal ablatives, locative absolutes, participial phrases, `इति` / `यत्`-`तत्` clauses, and major `–` seams in multi-clause compound chains.\n"
    "- **Breaking external sandhi across phrase/clause/quote newlines:** Prefer non-reverting splits at separable seams (`निश्चयादयं` → `निश्चयाद्  ` + newline + `अयं`). When external sandhi (`dīrgha`, `guṇa`, `vṛddhi`, `yaṇ`, `visarga`) fuses two distinct clauses, a `>` blockquote boundary, or a trailing `इति`/locative-absolute clause, revert the sandhi across the newline (never inline): e.g. `निश्चिते सतीक्षणादयः` → `निश्चिते सति  ` + newline + `ईक्षणादयः`; `पृष्टो मृत्युस्तस्यार्थस्य` → `पृष्टो मृत्युः  ` + newline + `तस्यार्थस्य`.\n"
    "- **Do not over-split:** Keep short single-clause sentences on one line; never break inside a single compound unit, inside `[[OLD|NEW]]`, or strand clitics (`च`, `वा`, `अपि`, `एव`, `हि`, `न`, `तु`)."
    if clause_nl
    else "### Inline-Only Line Flow\n"
    "- Unwrap hard-wrapped OCR line breaks within prose sentences into continuous paragraphs.\n"
    "- Keep verse/śloka pādas on separate lines ending with two spaces (`  `)."
  )
  sug_blk = (
    "### Source Errors & Doubtful Readings\n"
    "- Suggest clear OCR/spelling/grammar fixes inline as `[[OLD|NEW]]`; never silently alter source words.\n"
    "- Mark illegible spans as `[[??]]`."
    if sug
    else "### Source Words Policy\n- Do NOT alter source characters or emit `[[OLD|NEW]]`; perform separation and hyphenation only."
  )
  sections = [
    "You are an expert Sanskrit proofreader, sandhi-preserving hyphenator, and Markdown formatter.",
    "### Sanskrit Separation & Hyphenation Rules\n"
    "1. **Never revert sandhi:** Split the *surface result* of sandhi; never undo sandhi.\n"
    "2. **Absolute Veto:** Never split dīrgha (`आ`, `ई`, `ऊ`, `ॠ`), guṇa (`ए`, `ओ`), or vṛddhi (`ऐ`, `औ`) mergers (`धर्मार्थ`, `स्वप्रकाशाद्वितीय`, `महोत्सव`, `सदैव` stay joined).\n"
    "3. **Separable boundaries MUST be split:** yaṇ (`इत्य् एवम्`, `मध्व्-अरिः`), visarga (`रामो ऽस्ति`, `नमस् ते`), final `म्` before vowel (`फलम् अश्नुते`), consonant assimilation (`तद् धि`, `जगत्-कारणम्`), plain samāsa (`-`, and `–` at nested upapada seams). Apply to embedded Sanskrit in any script without hyphenating non-Sanskrit prose.",
    sug_blk,
    flow,
    "### Markdown & Structural Rules\n"
    "- Preserve `<<MULAM_...>>` and `<!-- ... -->` markers verbatim.\n"
    "- Format standalone page numbers as `[[P64]]` and footnotes as `[^ref]`.\n"
    "- Output ONLY the processed Markdown text with no surrounding code fences.",
  ]
  if extra:
    sections.append(f"### Additional Instructions\n{extra}")
  return "\n\n".join(sections)


def locate_adapter_and_input(require_adapter: bool = True) -> tuple[Path | None, Path]:
  adapter_dir, input_dir = None, None
  for dp, _, fns in os.walk("/kaggle/input"):
    if "adapter_config.json" in fns and adapter_dir is None:
      adapter_dir = Path(dp)
    if "job_config.json" in fns and input_dir is None:
      input_dir = Path(dp)
  if require_adapter and adapter_dir is None:
    raise FileNotFoundError("No LoRA adapter (adapter_config.json) found under /kaggle/input")
  if input_dir is None:
    raise FileNotFoundError("No input batch (job_config.json) found under /kaggle/input")
  return adapter_dir, input_dir


def build_chunk_runner(
  engine: str,
  base_model: str,
  adapter_dir: Path | None,
  sys_prompt: str,
  max_new_tokens: int = 2048,
  batch_size: int = 4,
  cfg_install_vllm: bool = False,
):
  use_vllm = False
  if engine in ("auto", "vllm"):
    try:
      import vllm  # noqa: F401
      use_vllm = True
    except ImportError:
      if cfg_install_vllm:
        try:
          print("[vllm] Installing vllm...", flush=True)
          subprocess.check_call([sys.executable, "-m", "pip", "install", "-q", "vllm"])
          import vllm  # noqa: F401
          use_vllm = True
        except Exception as e:
          print(f"[vllm] Install failed ({e}); falling back to peft", flush=True)
      elif engine == "vllm":
        raise

  if use_vllm:
    try:
      import torch
      from vllm import LLM, SamplingParams
      from transformers import AutoTokenizer

      tp = torch.cuda.device_count()
      awq_model = base_model if "AWQ" in base_model else f"{base_model}-AWQ"
      tokenizer = AutoTokenizer.from_pretrained(awq_model, trust_remote_code=True)
      is_single_gpu = tp <= 1
      llm_kwargs = dict(
        model=awq_model,
        dtype="float16",
        quantization="awq",
        tensor_parallel_size=max(1, tp),
        max_model_len=3584 if is_single_gpu else 4096,
        gpu_memory_utilization=0.90 if is_single_gpu else 0.72,
        max_num_batched_tokens=3584 if is_single_gpu else 4096,
        max_num_seqs=8 if is_single_gpu else 16,
        enforce_eager=True,
        speculative_config={"method": "ngram", "num_speculative_tokens": 5, "prompt_lookup_max": 4},
      )
      lora_req = None
      if adapter_dir is not None:
        from vllm.lora.request import LoRARequest
        llm_kwargs["enable_lora"] = True
        llm_kwargs["max_lora_rank"] = 32
        lora_req = LoRARequest("sanskrit-lora", 1, str(adapter_dir))
      llm = LLM(**llm_kwargs)

      def _run_vllm(chunks: list[str], extra_sys: str = "", rep_penalty: float = 1.06) -> list[str]:
        sp = f"{sys_prompt}\n\n{extra_sys}" if extra_sys else sys_prompt
        sampling = SamplingParams(temperature=0.0, max_tokens=max_new_tokens, repetition_penalty=rep_penalty)
        prompts = [
          tokenizer.apply_chat_template(
            [{"role": "system", "content": sp}, {"role": "user", "content": c}],
            tokenize=False, add_generation_prompt=True, enable_thinking=False,
          )
          for c in chunks
        ]
        try:
          outs = llm.generate(prompts, sampling, lora_request=lora_req) if lora_req else llm.generate(prompts, sampling)
          return [o.outputs[0].text.strip() for o in outs]
        except Exception as e:
          if len(chunks) == 1:
            print(f"[vllm] Single-chunk error ({e}); returning raw chunk", flush=True)
            return [chunks[0]]
          print(f"[vllm] Batch error ({e}); retrying per-chunk", flush=True)
          res = []
          for c, p in zip(chunks, prompts):
            try:
              o = llm.generate([p], sampling, lora_request=lora_req) if lora_req else llm.generate([p], sampling)
              res.append(o[0].outputs[0].text.strip())
            except Exception as e2:
              print(f"[vllm] Chunk fallback raw ({e2})", flush=True)
              res.append(c)
          return res

      return _run_vllm
    except Exception as e:
      if engine == "vllm":
        raise
      print(f"[vllm] Falling back to peft ({e})", flush=True)

  for pkg in ("bitsandbytes", "accelerate"):
    try:
      __import__(pkg)
    except ImportError:
      print(f"[peft] Installing {pkg}...", flush=True)
      subprocess.check_call([sys.executable, "-m", "pip", "install", "-q", "-U", pkg])
  if adapter_dir is not None:
    try:
      __import__("peft")
    except ImportError:
      print("[peft] Installing peft...", flush=True)
      subprocess.check_call([sys.executable, "-m", "pip", "install", "-q", "-U", "peft"])
  import torch
  from transformers import AutoModelForCausalLM, AutoTokenizer, BitsAndBytesConfig

  peft_model = base_model
  if peft_model.endswith("-AWQ") and adapter_dir is None:
    stem = peft_model[:-4]
    if stem == "Qwen/Qwen3-14B":
      peft_model = "unsloth/Qwen3-14B-bnb-4bit"
    elif stem == "Qwen/Qwen3-8B":
      peft_model = "unsloth/Qwen3-8B-bnb-4bit"
    else:
      peft_model = stem

  tok_src = str(adapter_dir) if adapter_dir is not None else peft_model
  print(f"[peft] Loading tokenizer from {tok_src}...", flush=True)
  tokenizer = AutoTokenizer.from_pretrained(tok_src, trust_remote_code=True)
  tokenizer.padding_side = "left"
  if tokenizer.pad_token_id is None:
    tokenizer.pad_token = tokenizer.eos_token
  load_kwargs = dict(
    device_map="auto",
    attn_implementation="sdpa",
    trust_remote_code=True,
    low_cpu_mem_usage=True,
  )
  if "bnb-4bit" not in peft_model.lower():
    load_kwargs["quantization_config"] = BitsAndBytesConfig(
      load_in_4bit=True, bnb_4bit_quant_type="nf4", bnb_4bit_use_double_quant=True, bnb_4bit_compute_dtype=torch.float16,
    )
    load_kwargs["dtype"] = torch.float16
  print(f"[peft] Loading model {peft_model}...", flush=True)
  base = AutoModelForCausalLM.from_pretrained(peft_model, **load_kwargs)
  if adapter_dir is not None:
    from peft import PeftModel
    model = PeftModel.from_pretrained(base, str(adapter_dir))
  else:
    model = base
  model.eval()
  print(f"[peft] Model ready on {next(model.parameters()).device} (batch_size={batch_size})", flush=True)
  first_dev = next(model.parameters()).device
  eos_ids = sorted({t for t in (tokenizer.eos_token_id, tokenizer.convert_tokens_to_ids("<|im_end|>"), tokenizer.convert_tokens_to_ids("<|endoftext|>")) if isinstance(t, int) and t >= 0})

  def _run_peft(chunks: list[str], extra_sys: str = "", rep_penalty: float = 1.06) -> list[str]:
    results = []
    bs = max(1, int(batch_size))
    sp = f"{sys_prompt}\n\n{extra_sys}" if extra_sys else sys_prompt
    i = 0
    while i < len(chunks):
      sub = chunks[i : i + bs]
      prompts = [
        tokenizer.apply_chat_template(
          [{"role": "system", "content": sp}, {"role": "user", "content": c}],
          tokenize=False, add_generation_prompt=True, enable_thinking=False,
        )
        for c in sub
      ]
      try:
        inp = {
          k: v.to(first_dev)
          for k, v in tokenizer(prompts, return_tensors="pt", padding=True, add_special_tokens=False).items()
        }
        in_len = inp["input_ids"].shape[1]
        with torch.no_grad(), torch.amp.autocast("cuda", dtype=torch.float16):
          gen = model.generate(
            **inp,
            max_new_tokens=max_new_tokens,
            do_sample=False,
            repetition_penalty=rep_penalty,
            pad_token_id=tokenizer.pad_token_id,
            eos_token_id=eos_ids,
          )
        for row in gen:
          txt = tokenizer.decode(row[in_len:], skip_special_tokens=True).strip()
          if txt.startswith("<think>") and "</think>" in txt:
            txt = txt.split("</think>", 1)[1].strip()
          results.append(txt)
        i += len(sub)
      except torch.OutOfMemoryError:
        torch.cuda.empty_cache()
        if bs > 1:
          bs = 1
          print("[peft] OOM at batch_size>1; falling back to batch_size=1", flush=True)
        else:
          raise
    return results

  return _run_peft


_WORD_RE = re.compile(r"[A-Za-z\u0900-\u097F]{4,}")


def check_chunk_integrity(cin: str, cout: str) -> tuple[bool, str]:
  c_nws = re.sub(r"\s+", "", cin)
  o_nws = re.sub(r"\s+", "", cout)
  if not o_nws:
    return False, "empty"
  ratio = len(o_nws) / max(1, len(c_nws))
  if ratio < 0.78:
    return False, f"truncated(ratio={ratio:.2f})"
  if ratio > 1.32 and len(o_nws) - len(c_nws) > 150:
    return False, f"bloated(ratio={ratio:.2f})"

  # Repetition-loop check on lines and 50-char windows
  from collections import Counter
  long_lines = [ln.strip() for ln in cout.splitlines() if len(ln.strip()) > 25]
  if long_lines:
    _, top_cnt = Counter(long_lines).most_common(1)[0]
    if top_cnt >= 4:
      return False, f"line_repeat(x{top_cnt})"
  if len(o_nws) > 300:
    step = 50
    slices = [o_nws[j : j + 45] for j in range(0, len(o_nws) - 45, step)]
    if slices:
      _, top_sc = Counter(slices).most_common(1)[0]
      if top_sc >= 4:
        return False, f"substr_repeat(x{top_sc})"

  # Opening/closing word anchors (catch silent drops at chunk boundaries)
  def _strip_boilerplate(s: str) -> str:
    kept = [
      ln for ln in s.splitlines()
      if not re.search(r"CC-0|Digitized by|eGangotri|Internet Archive|Research Library|Public Library|NYPL|Special Foreign Currency", ln, flags=re.IGNORECASE)
    ]
    return "\n".join(kept)

  in_clean = re.sub(r"<<MULAM_\d+>>|[-–*_`\[\]|()]", "", _strip_boilerplate(cin))
  out_norm = re.sub(r"[-–*_`\[\]|()]", "", cout).lower()
  head_words = [w.lower() for w in _WORD_RE.findall(in_clean[:260])[:5]]
  if len(head_words) >= 2:
    out_head = out_norm[:550]
    hits = sum(1 for w in head_words if w in out_head)
    if hits < min(2, len(head_words)):
      return False, f"dropped_head(hits={hits}/{len(head_words)})"
  tail_words = [w.lower() for w in _WORD_RE.findall(in_clean[-260:])[-5:]]
  if len(tail_words) >= 2:
    out_tail = out_norm[-550:]
    hits = sum(1 for w in tail_words if w in out_tail)
    if hits < min(2, len(tail_words)):
      return False, f"dropped_tail(hits={hits}/{len(tail_words)})"

  return True, "ok"


def _split_chunk_half(cin: str) -> list[str]:
  paras = [p.strip() for p in re.split(r"\n\s*\n+", cin.strip()) if p.strip()]
  if len(paras) >= 2:
    mid = len(paras) // 2
    return ["\n\n".join(paras[:mid]), "\n\n".join(paras[mid:])]
  lines = cin.splitlines()
  if len(lines) >= 2:
    mid = len(lines) // 2
    return ["\n".join(lines[:mid]), "\n".join(lines[mid:])]
  return [cin]


def run_verified_chunks(chunks: list[str], run_fn) -> list[str]:
  if not chunks:
    return []
  outs = run_fn(chunks)
  verified = []
  strict_note = (
    "CRITICAL: Output EVERY SINGLE sentence and word from the very first line to the very last line "
    "without dropping opening/closing fragments, summarizing, or repeating."
  )
  for idx, (cin, cout) in enumerate(zip(chunks, outs), 1):
    if len(re.sub(r"\s+", "", cin)) < 60:
      verified.append(cin)
      continue
    ok, reason = check_chunk_integrity(cin, cout)
    if ok:
      verified.append(cout)
      continue
    print(f"  [guard] Chunk {idx}/{len(chunks)} failed ({reason}); retrying...", flush=True)
    if len(cin) > 1000:
      halves = _split_chunk_half(cin)
      if len(halves) == 2:
        sub_outs = []
        for h in halves:
          ho = run_fn([h], extra_sys=strict_note, rep_penalty=1.10)[0]
          hok, hreason = check_chunk_integrity(h, ho)
          if hok:
            sub_outs.append(ho)
          else:
            print(f"  [guard] Sub-chunk failed ({hreason}); preserving raw span.", flush=True)
            sub_outs.append(f"<!-- TODO: proofread guard failed ({hreason}) -->\n{h}")
        verified.append("\n\n".join(sub_outs))
        continue
    retry_out = run_fn([cin], extra_sys=strict_note, rep_penalty=1.10)[0]
    ok2, reason2 = check_chunk_integrity(cin, retry_out)
    if ok2:
      verified.append(retry_out)
    else:
      print(f"  [guard] Chunk {idx} retry failed ({reason2}); preserving raw span.", flush=True)
      verified.append(f"<!-- TODO: proofread guard failed ({reason2}) -->\n{cin}")
  return verified


def main():
  ap = argparse.ArgumentParser()
  ap.add_argument("--base-model", default="Qwen/Qwen3-14B")
  ap.add_argument("--adapter-dir", default=None)
  ap.add_argument("--no-adapter", action="store_true")
  ap.add_argument("--input-dir", default=None)
  ap.add_argument("--out-dir", default="/kaggle/working/out_md")
  ap.add_argument("--engine", choices=["auto", "vllm", "peft"], default="auto")
  ap.add_argument("--resume", action="store_true")
  args = ap.parse_args()

  if args.input_dir:
    input_dir = Path(args.input_dir)
    adapter_dir = None if (args.no_adapter or not args.adapter_dir or args.adapter_dir == "none") else Path(args.adapter_dir)
  else:
    adapter_dir, input_dir = locate_adapter_and_input(require_adapter=False)
    if args.no_adapter:
      adapter_dir = None

  cfg_path = input_dir / "job_config.json"
  cfg = json.loads(cfg_path.read_text(encoding="utf-8")) if cfg_path.is_file() else {}
  if cfg.get("use_adapter") is False:
    adapter_dir = None
  elif adapter_dir is None and not args.no_adapter:
    raise FileNotFoundError("No LoRA adapter (adapter_config.json) found and job_config.json use_adapter != false")
  base_model = cfg.get("base_model", args.base_model)
  max_new_tokens = int(cfg.get("max_new_tokens", 2048))
  batch_size = int(cfg.get("batch_size", 4))
  install_vllm = bool(cfg.get("install_vllm", False))
  sys_prompt = cfg.get("custom_system_prompt") or build_prompt_from_cfg(cfg)

  md_files = sorted(p for p in input_dir.rglob("*.md") if p.name != "_index.md")
  print(f"[batch] Found {len(md_files)} .md files in {input_dir}; model={base_model}; adapter={adapter_dir}", flush=True)
  os.makedirs(args.out_dir, exist_ok=True)
  run_chunks = build_chunk_runner(args.engine, base_model, adapter_dir, sys_prompt, max_new_tokens=max_new_tokens, batch_size=batch_size, cfg_install_vllm=install_vllm)

  for idx, md_path in enumerate(md_files, 1):
    rel = md_path.relative_to(input_dir)
    dest = Path(args.out_dir) / rel
    if args.resume and dest.is_file() and dest.stat().st_size > 0:
      print(f"[{idx}/{len(md_files)}] Skip existing {rel}", flush=True)
      continue
    t_f = time.time()
    raw = md_path.read_text(encoding="utf-8")
    fm_m = _FRONTMATTER_RE.match(raw)
    fm = fm_m.group(0) if fm_m else ""
    body = raw[fm_m.end():] if fm_m else raw

    masked_body, masks = mask_mulam(body)
    chunks = split_chunks(masked_body, max_chars=int(cfg.get("max_chunk_chars", 1600)))
    out_chunks = run_verified_chunks(chunks, run_chunks) if chunks else []
    restored = restore_mulam("\n\n".join(out_chunks), masks)

    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(fm + restored + "\n", encoding="utf-8")
    print(f"[{idx}/{len(md_files)}] Wrote {rel} ({len(chunks)} chunks, {time.time() - t_f:.1f}s)", flush=True)


if __name__ == "__main__":
  import shutil, threading
  _snap_stop = False
  _out_dir_snap = Path("/kaggle/working/out_md")
  _snap_zip = Path("/kaggle/working/out_md.zip")
  def _snap_loop():
    while not _snap_stop:
      if _out_dir_snap.is_dir() and any(_out_dir_snap.rglob("*.md")):
        shutil.make_archive("/kaggle/working/out_md_tmp", "zip", _out_dir_snap)
        zt = Path("/kaggle/working/out_md_tmp.zip")
        if zt.is_file():
          zt.replace(_snap_zip)
      time.sleep(90)
  _t = threading.Thread(target=_snap_loop, daemon=True)
  _t.start()
  try:
    main()
  finally:
    _snap_stop = True
    if _out_dir_snap.is_dir() and any(_out_dir_snap.rglob("*.md")):
      shutil.make_archive("/kaggle/working/out_md_tmp", "zip", _out_dir_snap)
      zt = Path("/kaggle/working/out_md_tmp.zip")
      if zt.is_file():
        zt.replace(_snap_zip)
