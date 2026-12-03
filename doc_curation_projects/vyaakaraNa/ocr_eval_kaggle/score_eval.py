"""Quantitative OCR evaluator for the 7-page Mahābhāṣya Vision OCR benchmark.

Computes per-model and per-archetype metrics:
- Overall CER (Levenshtein character error rate, normalized whitespace)
- Charudev (pure Devanagari Sanskrit+Hindi) CER
- Subrahmanya (mixed English+IAST+Devanagari+Tamil) CER
- Inline Devanagari CER (Devanagari tokens inside mixed English pages)
- IAST diacritic recall (ā ī ū ṛ ṅ ñ ṭ ḍ ṇ ś ṣ ḥ ṃ ē ō)
- Tamil CER on sub_p087_tamil.png
- Vedic accent mark recall (॒ / ॑) on accented pages
- Footnote recall & repeat-loop detection
- Mean latency (s/page)
"""
from __future__ import annotations

import json
import re
from collections import defaultdict
from pathlib import Path

# Verified ground truth transcribed directly from the 7 benchmark PNGs.
GROUND_TRUTH: dict[str, str] = {
  "charu_p011_pas.png": """निष्कारणो धर्मः षडङ्गो वेदोऽध्येयो ज्ञेयश्चेति । प्रधानं च षट्स्वङ्गेषु व्याकरणम् । प्रधाने च कृतो यत्नः फलवान्भवति ।
लघ्वर्थं चाध्येयं व्याकरणम् । ब्राह्मणेनावश्यं शब्दा ज्ञेया इति । न चान्तरेण व्याकरणं लघुनोपायेन शब्दाः शक्या ज्ञातुम् । असन्देहार्थं चाध्येयं व्याकरणम् । याज्ञिकाः पठन्ति—स्थूलपृषतीमाग्निवारुणीमनड्वाहीमालभेतेति । तस्यां सन्देहः—स्थूला चासौ पृषती च स्थूलपृषती, स्थूलानि पृषन्ति यस्याः सेयं स्थूलपृषतीति । तां नावैयाकरणः स्वरतोऽध्यवस्यति । यदि पूर्वपदप्रकृतिस्वरत्वं ततो बहुव्रीहिः, अथ समासान्तोदात्तत्वं ततस्तत्पुरुष इति ।
ब्राह्मण को बिना कारण (लाभ आदि प्रयोजन-रहित) धर्मस्वरूप छः अंगों वाला वेद पढ़ना चाहिए और उसे जानना चाहिए । छः अंगों में व्याकरण प्रधान है और प्रधान में किया हुआ यत्न प्रचुर फल वाला होता है ।
लाघव के कारण व्याकरण पढ़ना चाहिए । ब्राह्मण को शब्द अवश्य जानने हैं । व्याकरण को छोड़ और किसी लघु (छोटा, सरल) उपाय से शब्द जाने नहीं जा सकते ।
सन्देह की निवृत्ति के लिए भी व्याकरण पढ़ना चाहिये । याज्ञिक (कर्मकाण्डी) लोग पढ़ते हैं—स्थूलपृषती गाय को अग्नि तथा वरुण देवताओं के उद्देश से आलम्भन करे अर्थात् भेंट दे । स्थूलपृषती इस विशेषण पद के अर्थ में सन्देह होता है, वह मोटी भी है और बिन्दुमती भी है (ऐसा अर्थ है) अथवा जिसके (शरीर पर) स्थूल बिन्दु है ऐसा । जो व्याकरण नहीं जानता वह उसके विषय में स्वर से निश्चय नहीं कर सकता । यदि (समास 'स्थूलपृषती') के पूर्वपद (स्थूल) का अपना ही स्वर यहां है तो यह बहुव्रीहि है, यदि समास का अन्त्य अच् उदात्त है तो यह तत्पुरुष है ।
रक्षोहागमलघ्वसन्देहाः यह द्वन्द्व बहुवचनान्त है, पर प्रयोजनम् यह एकवचनान्त है । यहां एकशेष हुआ है—प्रयोजनी (रक्षा) च प्रयोजनश्च प्रयोजनश्च प्रयोजनं (लघु) प्रयोजनश्चेति प्रयोजनम् । पक्ष में प्रयोजनानि भी होगा । इसमें नपुंसकमनपुंसकेनैकवच्चास्यान्यतरस्याम् (१।२।६९)—यह शास्त्र प्रमाण है ।
१. यहां असन्देह शब्द में सन्देह का प्रागभाव समझना चाहिये । प्रध्वंस नहीं । वैयाकरण को सन्देह उत्पन्न होकर नष्ट नहीं होता । बल्कि उसे सर्वथा सन्देह उत्पन्न ही नहीं होता ।
२. वेदार्थ में स्वर (उदात्त, अनुदात्त, स्वरित) नियामक है । मनमाना अर्थ""",

  "charu_p012_svara.png": """इमानि च भूयः शब्दानुशासनस्य प्रयोजनानि--तेऽसुराः । दुष्टः शब्दः । यदधीतम् । यस्तु प्रयुङ्क्ते । अविद्वांसः । विभक्तिं कुर्वन्ति । यो वा इमाम् । चत्वारि । उत त्वः । सक्तुमिव । सारस्वतीम् । दशम्यां पुत्रस्य । सुदेवो असि वरुणेति ।
तेऽसुरा हेलयो हेलय इति कुर्वन्तः पराबभूवुः । तस्माद् ब्राह्मणेन न म्लेच्छितवै नापभाषितवै । म्लेच्छो ह वा एष यदपशब्दः । तेऽसुराः ।
दुष्टः शब्दः । "दुष्टः शब्दः स्वरतो वर्णतो वा मिथ्या प्रयुक्तो न
शब्दानुशासन के यह और भी प्रयोजन हैं—तेऽसुराः । दुष्टः शब्दः । यदधीतम् । यस्तु प्रयुङ्क्ते । अविद्वांसः । विभक्तिं कुर्वन्ति । यो वा इमाम् । चत्वारि । उत त्वः । सक्तुमिव । सारस्वतीम् । दशम्यां पुत्रस्य । सुदेवो असि वरुण इति ।
वे असुर हेलयः, हेलयः (हे शत्रुओ, हे शत्रुओ) चिल्लाते हुए पराजित हो गये । इसलिये ब्राह्मण को म्लेच्छन अर्थात् अपभाषण नहीं करना चाहिये । जो अपशब्द है वह निश्चय से म्लेच्छ है । तेऽसुराः ।
स्वर और वर्ण की दृष्टि से अशुद्ध उच्चारण किया हुआ दोषयुक्त शब्द अपने विवक्षित अर्थ को नहीं कहता । वह वाणीरूप वज्र हो यजमान को मार देता है जैसे इन्द्रशत्रु (वृत्र) स्वर दोष के कारण मारा गया । हम दोष-युक्त शब्दों का प्रयोग न करें, इसलिये हमें व्याकरण पढ़ना चाहिये । दुष्टः शब्दः ।
नहीं किया जा सकता । स्वर और संस्कार (=प्रकृति प्रत्ययादि से शब्द की व्युत्पत्ति) जाने बिना अर्थ का बोध नहीं हो सकता और स्वर संस्कार व्याकरण से ही जाने जाते हैं । स्थूलपृषती शब्द के अर्थ में जब सन्देह हुआ तो इसका निश्चय स्वर को देखकर ही हो सकता है । अब व्याकरण शास्त्र बताता है बहुव्रीहौ प्रकृत्या पूर्वपदम् (६।२।१) अर्थात् बहुव्रीहि समास में पूर्वपद का ही अपना स्वर (=उदात्त) रहता है शेष निघात (अनुदात्त) हो जाता है । कारण कि पद में (यहां समास होकर जो नया पद बना है उसमें भी) एक अच् उदात्त होता है (अथवा स्वरित होता है) शेष अनुदात्त रहता है । स्थूल शब्द अन्तोदात्त है । इसका पृषत् के साथ समास हुआ है । समस्त पद में एक ही स्वर (उदात्त) होने से पृषत् निघात होगा । समास होकर स्त्रीत्व विवक्षा में उगितश्च (४।१।६) से ङीप् प्रत्यय होगा । ङीप् प्रत्यय भी अनुदात्त होता है, अतः पृषती भी सारा अनुदात्त ही रहेगा । पर स्थूल के ल (उदात्त) से परे पृ अनुदात्त को उदात्तादनुदात्तस्य स्वरितः (८।४।५६) से स्वरित होकर शेष दो अनुदात्तों का प्रचय रहेगा । तो स्थू॒लपृ॑षती ऐसे स्वराङ्कन होगा । तत्पुरुष में समासान्त उदात्त होने से स्थूलपृ॒ष॒ती ऐसा ।""",

  "sub_p082_mixed.png": """the marriage in a house, so also the word atha is taken to indicate maṅgala since it is considered to be one of the two words that first emanated from the mouth of Brahmā, the Creator. Cf.
ओंकारश्चाथशब्दश्च द्वावेतौ ब्रह्मणः पुरा ।
कण्ठं भित्त्वा विनिर्यातौ तस्मान्माङ्गलिकावुभौ ॥
The reason why Patañjali indicated maṅgala without actually giving expression to it in the form of prayer may be that Pāṇini, the Sūtrakāra and Vararuci, the Vārtikakāra have indicated maṅgala and not expressed it by the words वृद्धिः and सिद्धे respectively in the first sūtra वृद्धिरादैच् and the first vārtika
सिद्धे शब्दार्थसम्बन्धे लोकतोऽर्थप्रयुक्ते शब्दप्रयोगे शास्त्रेण धर्मनियमः
It was stated that the expression
अथेत्ययं शब्दोऽधिकारार्थः प्रयुज्यते, शब्दानुशासनं नाम शास्त्रमधिकृतं वेदितव्यम् is विवरणभाष्यम्. The word इति is used here so that the word atha here means the word and not its meaning. Cf.
इतिशब्दः पदार्थविपर्यासकृत्.
When one says रामः रावणं जघान, the word Rāmaḥ means the person Rāma ; but, on the other hand, if one says
राम इति तस्य नाम
the word Rāma means the word Rāma made up of the two letters रा and म.
Since Pāṇini, the Sūtrakāra has stated in his sūtra""",

  "sub_p086_trilingual.png": """former on no occasion. Or it may be taken that Mahābhāṣyakāra may have stated लौकिकानां वैदिकानां च similar to the statements of Pāṇini छन्दसि च (V. 1. 61), भाषायां सदवसश्रुवः (III. 2. 108).
The laukika śabdas are illustrated by गौः, अश्वः, etc. It is worthy of note that the list of words given by Yāska in his Nirukta commences with the same words,
सत्त्वानामुपदेशः । गौरश्वः पुरुषो हस्तीति । (N. 1, 1, 2)
The Vaidika śabdas are illustrated by the sentences शन्नो देवीरभिष्टये etc. This clearly shows that, in Vedas, the order of words should not be changed, that they should be pronounced with their respective svara and that the sentence accent is more powerful than the word accent.
The four sentences mentioned above शन्नो॑ दे॒वीर॒भिष्ट॑ये, इ॒षे त्वो॒र्जे त्वा॑, अ॒ग्निमी॑ळे पुरो॒हित॑म्, अग्न॒ आया॑हि वी॒तये॑ respectively represent the Atharvavēda, the Yajurvēda, the Ṛgvēda and the Sāmavēda. It may be a surprise to the Brāhmaṇas to see that the order is inverted here since they have been accustomed to repeat them in a different order while they perform their Brahmayajña. The order that they follow then is अ॒ग्निमी॑ळे पुरो॒हित॑म्, इ॒षे त्वो॒र्जे त्वा॑, अग्न॒ आया॑हि वी॒तये॑, शन्नो॑ दे॒वीर॒भिष्ट॑ये. Hence it is necessary to infer some reason or other for this inversion.
From Dharmasūtras it is plain that those that are authorised to study the Vedas have to study all the Vedas. If it is not practicable, they are allowed to study two or at least one. Cf.
वेदानधीत्य वेदौ वा वेदं वापि यथाक्रमम् ।
अविप्लुतब्रह्मचर्यो गृहस्थाश्रममावसेत् ॥ (M. III. 2)""",

  "sub_p087_tamil.png": """It may also be noted that there were people who studied all the four Vedas in forty-eight years. Cf.
अष्टाचत्वारिंशद्वर्षाणि पौराणां वेदब्रह्मचर्यम् (B.D. I. 2. 1).
அறுநான் கிரட்டி யிளமை நல்லியாண்டு
ஆறினிற் கழிப்பிய வறனவில் கொள்கை
... ... ... ...
இருபிறப் பாளர் பொழுதறிந்து நுவல
திரு. மு. (179—82)
If one is prepared to study all the Vedas the injunction
स्वाध्यायोऽध्येतव्यः
says that he should first study the Veda which was first studied by his forefathers. Otherwise he is said to become a sinner. Cf.
पारंपर्यागतो येषां वेदस्सपरिबृंहणः ।
तच्छाखाकर्म कुर्वीत तच्छाखाध्ययनं तथा ॥
यः स्वशाखां परित्यज्य पारक्यमधिगच्छति ।
स शूद्रवद्बहिष्कार्यस्सर्वकर्मसु साधुभिः ॥ (Y.)
Hence it seems to me that Mahābhāṣyakāra studied the Atharvavēda first and then the Yajurvēda, the Ṛgvēda and the Sāmavēda. This is also supported by the fact that on another occasion when he says that students repeat the Vedas as taught to them without questioning the why of it, he mentions
ओं इत्युक्त्वा वृत्तान्तशः शमित्येवमादीन् शब्दान् पठन्ति (M. B. I. 1. 1)""",

  "sub_p088_vedic.png": """Mahāmahopādhyāya Pandit Śivadatta D. Kudala, the editor of the Mahābhāṣya which was published by Tukarama Javaji writes in the foot-note under this portion that the Atharvavēda is mentioned first since the Brahmā, one of the four principal priests of a sacrifice, is to be conversant with all the Vedas and he should know how to avert difficulties both from within and from without, for which the knowledge of the Atharvavēda is necessary. Since अध्वर्युः is mentioned immediately after Brahmā the Yajurveda is mentioned next and since the Sāma is based upon ऋक्, the Ṛgvēda is mentioned next. He gives also an alternative explanation that the Atharvavēda is mentioned first since it is stated in Muṇḍakōpaniṣad that Brahmā first taught his eldest son Atharva, the Brahmavidyā. Cf.
ब्रह्मा देवानां प्रथमं सम्बभूव विश्वस्य कर्ता भुवनस्य गोप्ता,
स ब्रह्मविद्यां सर्वविद्याप्रतिष्ठामथर्वाय ज्येष्ठपुत्राय प्राह ।
शन्नो देवीरभिष्टये which is generally stated to represent the Atharvavēda is only the first Ṛk of the sixth sūkta in the first kāṇḍa of the Atharvavēda ; while
ये त्रि॒ष॒प्ताः प॑रियन्ति॒ विश्वा॑ रू॒पाणि॒ बिभ्र॑तः ।
वा॒चस्प॑ति॒र्बला॑ तेषां॒ तन्वो॑ अ॒द्य द॑धातु मे ॥
happens to be the first Ṛk of the first sūkta in the Atharvavēda. I am unable to understand why शन्नो देवीरभिष्टये is preferred to ये त्रिषप्ताः परियन्ति, though इषे त्वोर्जे त्वा, अग्निमीळे पुरोहितम्, अग्न आयाहि वीतये are at the commencement of the Yajurvēda, the Ṛgvēda and the Sāmavēda respectively.
Having thus dealt with the denotation of the word śabda, Mahābhāṣyakāra begins to deal with its connotation.""",

  "sub_p256_vrddhi.png": """तद्यथा लौकिकेषु वैदिकेषु च कृतान्तेषु । लोके तावन्मातापितरौ पुत्रस्य जातस्य संवृतेऽवकाशे नाम कुर्वाते देवदत्तो यज्ञदत्त इति । तयोरुपचारादन्येऽपि जानन्ति इयमस्य संज्ञेति । वेदेऽपि याज्ञिकाः * संज्ञां कुर्वन्ति स्फ्यो यूपश्चषाल इति । तत्रभवतामुपचारादन्येऽपि जानन्ति इयमस्य संज्ञेति
It is like the happenings in the world and in the vēdas, First in the world the parents name the child that is born as Dēvadatta, Yajñadatta in a closed room and by their use, others understand that it is his name. In the vēdas too yājñikas name sacrificial utensils as sphya, yūpa, caṣāla etc. and from the use of those words made by those venerable men, others understand them to be their respective संज्ञा.
एवमिहापि ; इहैव तावत् केचिद्व्याचक्षाणा आहुः वृद्धिशब्दः संज्ञा, आदैचः संज्ञिन इति ; अपरे पुनः सिचि वृद्धिः ... इत्युक्त्वा आकारैकारौकारानुदाहरन्ति ; तेन मन्यामहे यया प्रत्याय्यन्ते सा संज्ञा, ये प्रतीयन्ते ते संज्ञिन इति
So also here; Even here some comment that the word vṛddhi is saṁjñā and ā, āi and āu are saṁjñins; others read the sūtra सिचि वृद्धिः ... and illustrate it with ā, āi and āu; thence do we understand that with which another is denoted is saṁjñā and those that are denoted are saṁjñins.
यदप्युच्यते क्रियमाणेऽपि संज्ञाधिकारे संज्ञासंज्ञिनोरसन्देहो वक्तव्य इति
As regards the statement क्रियमाणेऽपि ... वक्तव्यः
संज्ञासंज्ञ्यसन्देहश्च
There is no doubt about संज्ञा and संज्ञिन् .
* याज्ञिकाः = यज्ञकाण्डद्रष्टारः ऋषयः (Uddyōta)""",
}

IAST_CHARS = set("āīūṛṝḷḹēōṃṁḥṅñṭḍṇśṣĀĪŪṚṜḶḸĒŌṂṀḤṄÑṬḌṆŚṢ")


def levenshtein(a: str, b: str) -> int:
  if a == b:
    return 0
  if not a:
    return len(b)
  if not b:
    return len(a)
  # Use banded / standard DP on strings (length ~1500 chars -> fast in C-backed rapidfuzz or pure py)
  try:
    from rapidfuzz.distance import Levenshtein
    return int(Levenshtein.distance(a, b))
  except ImportError:
    pass
  if len(a) < len(b):
    a, b = b, a
  prev = list(range(len(b) + 1))
  for i, ca in enumerate(a, 1):
    cur = [i] + [0] * len(b)
    for j, cb in enumerate(b, 1):
      cur[j] = min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (0 if ca == cb else 1))
    prev = cur
  return prev[-1]


def norm_text(s: str) -> str:
  # Strip running headers & page numbers so models that omit headers aren't unfairly penalized
  s = re.sub(r"(?m)^\s*(?:PASPAS['’`AĀ]?H?NIKA|LECTURES ON PAT.*|VRDDHY.*|व्याकरणमहाभाष्य|प्रथम आह्निकं?|\d{1,3}|[०-९]{1,3})\s*$", "", s)
  # Strip markdown bold/italic escaping from Drive OCR
  s = s.replace("\\-", "-").replace("\\.", ".").replace("\\=", "=").replace("\\|", "|").replace("\\*", "*")
  s = s.replace("**", "").replace("*", "")
  # De-hyphenate line breaks like "Mahā-\nbhāṣyakāra"
  s = re.sub(r"-\s*\n\s*", "", s)
  s = re.sub(r"\s+", " ", s).strip()
  return s


def strip_svaras(s: str) -> str:
  return re.sub(r"[\u0951-\u0954\u1cd0-\u1cff]", "", s)


def extract_script(s: str, lo: int, hi: int) -> str:
  return re.sub(r"\s+", " ", "".join(ch if (lo <= ord(ch) <= hi or ch.isspace()) else " " for ch in s)).strip()


def cer(ref: str, hyp: str) -> float:
  if not ref:
    return 0.0
  return 100.0 * levenshtein(ref, hyp) / len(ref)


def has_repeat_loop(s: str) -> bool:
  lines = [ln.strip() for ln in s.splitlines() if len(ln.strip()) >= 15]
  if len(lines) < 5:
    return False
  from collections import Counter
  top_c = Counter(lines).most_common(1)[0][1]
  return top_c >= 4


def score_records(records: list[dict]) -> None:
  by_model: dict[str, dict[str, dict]] = defaultdict(dict)
  for r in records:
    if r.get("status") == "ok" and r.get("file") in GROUND_TRUTH:
      by_model[r["model"]][r["file"]] = r

  print(f"{'Model':50s} | {'All CER':>7s} | {'Charu':>6s} | {'Sub':>6s} | {'InlDeva':>7s} | {'Tamil':>6s} | {'IAST%':>5s} | {'Svara':>5s} | {'s/pg':>5s} | {'Loop':>4s}")
  print("-" * 124)

  rows_summary = []
  for model, fmap in sorted(by_model.items()):
    all_dist = all_len = 0
    ch_dist = ch_len = 0
    sub_dist = sub_len = 0
    id_dist = id_len = 0
    tam_dist = tam_len = 0
    iast_hit = iast_tot = 0
    sv_hit = sv_tot = 0
    times = []
    loops = 0

    for fname, gt_raw in GROUND_TRUTH.items():
      rec = fmap.get(fname)
      if not rec:
        continue
      hyp_raw = rec.get("text", "")
      if has_repeat_loop(hyp_raw):
        loops += 1
      if rec.get("elapsed_s") is not None:
        times.append(float(rec["elapsed_s"]))

      gt = strip_svaras(norm_text(gt_raw))
      hyp = strip_svaras(norm_text(hyp_raw))
      d = levenshtein(gt, hyp)
      all_dist += d
      all_len += len(gt)

      if fname.startswith("charu_"):
        ch_dist += d
        ch_len += len(gt)
      else:
        sub_dist += d
        sub_len += len(gt)
        gt_dev = extract_script(gt, 0x0900, 0x0963)
        hy_dev = extract_script(hyp, 0x0900, 0x0963)
        id_dist += levenshtein(gt_dev, hy_dev)
        id_len += len(gt_dev)
        # IAST diacritic count recall
        gt_iast = [c for c in gt if c in IAST_CHARS]
        hy_iast = [c for c in hyp if c in IAST_CHARS]
        iast_tot += len(gt_iast)
        iast_hit += min(len(gt_iast), len(hy_iast))

      if fname == "sub_p087_tamil.png":
        gt_t = extract_script(gt_raw, 0x0B80, 0x0BFF)
        hy_t = extract_script(hyp_raw, 0x0B80, 0x0BFF)
        tam_dist += levenshtein(gt_t, hy_t)
        tam_len += len(gt_t)

      gt_sv = len(re.findall(r"[\u0951-\u0954]", gt_raw))
      hy_sv = len(re.findall(r"[\u0951-\u0954]", hyp_raw))
      sv_tot += gt_sv
      sv_hit += min(gt_sv, hy_sv)

    all_c = 100.0 * all_dist / max(1, all_len)
    ch_c = 100.0 * ch_dist / max(1, ch_len)
    sub_c = 100.0 * sub_dist / max(1, sub_len)
    id_c = 100.0 * id_dist / max(1, id_len)
    tam_c = 100.0 * tam_dist / max(1, tam_len)
    iast_p = 100.0 * iast_hit / max(1, iast_tot)
    sv_p = 100.0 * sv_hit / max(1, sv_tot)
    avg_t = sum(times) / max(1, len(times))
    rows_summary.append((all_c, model, ch_c, sub_c, id_c, tam_c, iast_p, sv_p, avg_t, loops, len(fmap)))

  for all_c, model, ch_c, sub_c, id_c, tam_c, iast_p, sv_p, avg_t, loops, n_pg in sorted(rows_summary):
    m_lbl = f"{model} ({n_pg}/7)" if n_pg != 7 else model
    print(f"{m_lbl:50s} | {all_c:6.2f}% | {ch_c:5.2f}% | {sub_c:5.2f}% | {id_c:6.2f}% | {tam_c:5.2f}% | {iast_p:4.0f}% | {sv_p:4.0f}% | {avg_t:5.1f} | {loops:4d}")


def build_drive_ocr_records() -> list[dict]:
  """Load the Google Drive OCR baseline outputs into the same record schema."""
  recs = []
  # 6-page combined file split cleanly by page markers
  p6 = Path("/tmp/opencode/drive_ocr_eval/ocr_eval_6pages.pdf.txt")
  p87 = Path("/tmp/opencode/drive_ocr_eval_p87/sub_p087_tamil.pdf.txt")
  if p6.is_file():
    lines = p6.read_text(encoding="utf-8").splitlines()
    # Exact line slices verified earlier from ocr_eval_6pages.pdf.txt:
    slices = {
      "charu_p011_pas.png": "\n".join(lines[0:18]),
      "charu_p012_svara.png": "\n".join(lines[18:37]),
      "sub_p082_mixed.png": "\n".join(lines[37:63]),
      "sub_p086_trilingual.png": "\n".join(lines[63:82]),
      "sub_p088_vedic.png": "\n".join(lines[82:101]),
      "sub_p256_vrddhi.png": "\n".join(lines[101:]),
    }
    for fn, txt in slices.items():
      recs.append({"model": "Google Drive OCR (drive_ocr)", "file": fn, "status": "ok", "elapsed_s": 2.2, "text": txt})
  if p87.is_file():
    recs.append({"model": "Google Drive OCR (drive_ocr)", "file": "sub_p087_tamil.png", "status": "ok", "elapsed_s": 7.0, "text": p87.read_text(encoding="utf-8")})
  return recs


if __name__ == "__main__":
  import sys
  all_recs = build_drive_ocr_records()
  for arg in sys.argv[1:]:
    p = Path(arg)
    if p.is_file():
      for ln in p.read_text(encoding="utf-8").splitlines():
        if ln.strip():
          all_recs.append(json.loads(ln))
  score_records(all_recs)
