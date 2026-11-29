"""Dharmasūtra / Sūtra alignment, repair, footnote-scoping, and wrapper helpers.

Shared tooling for integrating pre-split translations (such as Bühler's SBE
volumes) into chapter-organized sūtra ``sarva-prastutiH/`` trees — handling
1:1, k:1 (merged sūtras), 1:2 (combined English covering two sūtras), 0:1
(Sanskrit without translation), and 1:0 (English sūtras absent in the Sanskrit
edition), scoping per-file footnote IDs without collisions, and enforcing
``define_footnotes_near_use`` + ``सर्वा अवतारिकाः`` / ``सर्वाष् टीकाः`` layout.
"""

from __future__ import annotations

import dataclasses
import math
import os
from pathlib import Path
from typing import Any

import regex
from indic_transliteration import sanscript
from scipy.optimize import linear_sum_assignment

from doc_curation.llm.proofreader.interleave_aligner import _clean_sanskrit_surface
from doc_curation.llm.proofreader.translation_aligner import (
  _iast_slp1_tokens,
  align_cores_to_formatted_translation,
)
from doc_curation.md.content_processor.commentary import helper as commentary_helper
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.md.content_processor.footnote import helper as footnote_helper

_FRONTMATTER_RE = regex.compile(
  r"\A(?:\+\+\+.*?\n\+\+\+|---.*?\n---)[ \t]*(?:\n|$)",
  flags=regex.DOTALL,
)
_DEV_DIGITS = str.maketrans("0123456789", "०१२३४५६७८९")
_ASCII_DIGITS = str.maketrans("०१२३४५६७८९", "0123456789")

# High-precision Dharmasūtra Sanskrit stem -> English lexical stems for monotonic DP.
DHARMA_LEXICON: dict[str, tuple[str, ...]] = {
  "वेद": ("veda", "vedic", "sacred learning", "sacred text"),
  "धर्म": ("law", "duty", "sacred law", "merit"),
  "ब्राह्मण": ("brāhmaṇa", "brahmana", "brāhmaṇī"),
  "क्षत्रिय": ("kṣatriya", "kshatriya"),
  "राजन्य": ("kṣatriya", "rājanya"),
  "वैश्य": ("vaiśya", "vaisya"),
  "शूद्र": ("śūdra", "sudra"),
  "आचार्य": ("teacher", "ācārya", "spiritual teacher"),
  "गुरु": ("teacher", "guru", "elder"),
  "शिष्य": ("pupil", "student"),
  "अन्तेवासि": ("pupil", "disciple"),
  "उपनयन": ("initiation", "initiate", "initiated"),
  "सावित्री": ("sāvitrī", "gāyatrī"),
  "मेखला": ("girdle",),
  "अजिन": ("skin", "deer"),
  "दण्ड": ("staff", "punish", "fine", "staves"),
  "वासांसि": ("garment", "cloth"),
  "वस्त्र": ("garment", "cloth", "dress"),
  "आचामे": ("sip", "sip water"),
  "आचमन": ("sipping",),
  "शौच": ("purif", "purity", "pure", "clean"),
  "अशौच": ("impure", "impurity", "defile"),
  "स्नात्व": ("bathe", "bath", "ablution"),
  "स्नान": ("bathe", "bath", "ablution"),
  "स्नाय": ("bathe", "bath", "ablution"),
  "अद्भि": ("water",),
  "उदक": ("water", "libation"),
  "अप": ("water",),
  "अग्नि": ("fire", "agni"),
  "होम": ("oblation", "offer", "burnt"),
  "जुहोति": ("offer", "oblation", "sacrifice"),
  "जुहुया": ("offer", "oblation"),
  "हवि": ("offering", "oblation", "food"),
  "भिक्ष": ("alms", "beg"),
  "भैक्ष": ("alms", "beg"),
  "स्वाध्याय": ("recit", "study", "lesson"),
  "अध्ययन": ("study", "recit"),
  "अनध्याय": ("intermission", "forbidden to study", "vacation"),
  "अतिथि": ("guest",),
  "मधुपर्क": ("madhuparka", "honey-mixture"),
  "श्राद्ध": ("śrāddha", "funeral"),
  "सपिण्ड": ("sapiṇḍa", "blood-relation"),
  "प्रायश्चित्त": ("penance", "expiation"),
  "कृच्छ्र": ("kṛcchra", "penance"),
  "चान्द्रायण": ("cāndrāyaṇa",),
  "उपवास": ("fast", "fasting"),
  "अनश्न": ("fast", "without eating"),
  "अहोरात्र": ("day and a night",),
  "त्र्यह": ("three days", "three (days"),
  "दशरात्र": ("ten days", "ten (days"),
  "द्वादश": ("twelve",),
  "अष्ट": ("eight",),
  "पञ्च": ("five", "fifth"),
  "षट्": ("six",),
  "सप्त": ("seven",),
  "त्रि": ("three", "thrice"),
  "द्वि": ("two", "twice"),
  "मास": ("month",),
  "संवत्सर": ("year",),
  "वर्ष": ("year",),
  "स्त्री": ("woman", "female", "wife", "women"),
  "भार्या": ("wife", "wives"),
  "कन्या": ("maiden", "daughter", "girl"),
  "दुहितृ": ("daughter",),
  "पुत्र": ("son", "child"),
  "पितृ": ("father", "manes", "ancestors"),
  "मातृ": ("mother",),
  "भ्रातृ": ("brother",),
  "दायाद": ("heir", "inherit", "partition"),
  "रिक्थ": ("estate", "property", "heritage"),
  "विभाग": ("divide", "division", "partition"),
  "साक्षि": ("witness",),
  "ऋण": ("debt",),
  "वृद्धि": ("interest",),
  "स्तेय": ("theft", "steal", "thief"),
  "सुरा": ("spirituous liquor", "liquor"),
  "भ्रूण": ("brāhmaṇa", "embryo", "learned"),
  "शव": ("corpse", "dead body"),
  "मृत": ("dead", "dies", "death"),
  "प्रेत": ("deceased", "dead"),
  "राज": ("king", "royal"),
  "दूत": ("messenger",),
  "चौर": ("thief", "robber"),
  "मांस": ("meat", "flesh"),
  "मधु": ("honey",),
  "क्षुद्र": ("small", "insects"),
  "गौ": ("cow", "kine", "ox"),
  "अश्व": ("horse",),
  "श्व": ("dog",),
  "मार्जार": ("cat",),
  "सर्प": ("snake",),
  "मण्डूक": ("frog",),
  "विवाह": ("marriage", "wedding"),
  "ऋतु": ("season", "courses"),
  "रजस्वला": ("courses", "menstruating"),
  "उदक्या": ("courses", "menstruating"),
  "चण्डाल": ("cāṇḍāla", "kāṇḍāla"),
  "चाण्डाल": ("cāṇḍāla", "kāṇḍāla"),
  "पतित": ("outcast",),
  "अभिशस्त": ("abhiśasta", "accursed"),
  "अवकीर्णी": ("violates the vow", "unchaste"),
  "व्रात्य": ("vrātya",),
  "एके": ("some",),
  "अपरे": ("others", "some"),
  "वा": ("or",),
  "न ": ("not", "no ", "nor", "shall not"),
  "अन्यत्र": ("except",),
  "पूर्व": ("former", "before", "preceding"),
  "उत्तर": ("latter", "after", "following"),
  "एवम्": ("thus", "likewise", "same"),
  "तथा": ("likewise", "same", "so "),
  "प्रजा": ("offspring", "children"),
  "यज्ञ": ("sacrifice",),
  "देव": ("god", "deit"),
  "पितर": ("manes", "ancestors"),
  "ऋषि": ("ṛṣi", "sages"),
  "नरक": ("hell",),
  "स्वर्ग": ("heaven",),
  "पुण्य": ("merit", "pure"),
  "पाप": ("sin", "guilt"),
  "एनस्": ("sin", "guilt"),
  "प्राणायाम": ("breath", "prāṇāyāma"),
  "गायत्री": ("gāyatrī",),
  "अघमर्षण": ("aghamarṣaṇa",),
  "व्याहृति": ("vyāhṛti",),
  "प्रणव": ("om", "syllable om"),
  "ओं": ("om",),
  "श्रोत्रिय": ("śrotriya", "learned in the veda"),
  "स्नातक": ("snātaka",),
  "ब्रह्मचार": ("student", "chaste"),
  "हुत": ("offerings", "oblation"),
  "मार्ज": ("wip",),
  "धावन": ("wash",),
  "गृहस्थ": ("householder",),
  "वानप्रस्थ": ("hermit", "ascetic"),
  "भिक्षु": ("ascetic", "mendicant"),
  "परिव्राज": ("ascetic",),
  "यति": ("ascetic",),
  "मौन": ("silence", "silent"),
  "सत्य": ("truth",),
  "अनृत": ("untruth", "false"),
  "दान": ("gift", "give", "liberality"),
  "प्रतिग्रह": ("accept", "gift", "present"),
  "अभोज्य": ("forbidden", "not be eaten"),
  "भोज्य": ("eaten", "food"),
  "अन्न": ("food",),
  "पय": ("milk",),
  "घृत": ("clarified butter", "butter"),
  "दधि": ("sour milk", "curds"),
  "यव": ("barley",),
  "तिल": ("sesamum",),
  "तण्डुल": ("rice",),
  "भूमि": ("earth", "land", "ground"),
  "हस्त": ("hand",),
  "पाद": ("foot", "feet"),
  "शिर": ("head",),
  "मुख": ("mouth", "face"),
  "चक्षु": ("eye", "sight"),
  "हृदय": ("heart",),
  "मन": ("mind",),
  "मूर्ख": ("fool", "ignorant"),
  "भस्म": ("ashes",),
  "ज्वल": ("brilliant", "blazing", "fire"),
  "अतिक्रम": ("neglect", "transgress"),
  "व्यतिक्रम": ("transgress", "neglect"),
  "अवर": ("later", "modern", "weaker"),
  "दौर्बल्य": ("weakness",),
  "तुल्यबल": ("equal force",),
  "विकल्प": ("either", "option"),
  "प्रथम": ("first",),
  "द्वितीय": ("second",),
  "तृतीय": ("third",),
  "चतुर्थ": ("fourth",),
  "पञ्चम": ("fifth",),
  "षष्ठ": ("sixth",),
  "सप्तम": ("seventh",),
  "अष्टम": ("eighth",),
  "नवम": ("ninth",),
  "दशम": ("tenth",),
  "एकादश": ("eleventh",),
  "द्वादश": ("twelfth", "twelve"),
  "षोडश": ("sixteenth", "sixteen"),
  "विंश": ("twenty", "twentieth"),
  "त्रिंश": ("thirty",),
  "शत": ("hundred",),
  "सहस्र": ("thousand",),
  "काम्य": ("fulfilment",),
  "गर्भ": ("conception", "embryo", "miscarriage"),
  "जन्म": ("birth",),
  "वर्ण": ("caste",),
  "सवर्ण": ("equal caste", "same caste"),
  "अनुलोम": ("direct order", "anuloma"),
  "ब्राह्म": ("brāhma",),
  "प्राजापत्य": ("prājāpatya",),
  "आर्ष": ("ārṣa", "ārsha"),
  "दैव": ("daiva",),
  "गान्धर्व": ("gāndharva",),
  "आसुर": ("āsura",),
  "राक्षस": ("rākṣasa",),
  "पैशाच": ("paiśāca",),
  "बलिकर्म": ("bali", "offerings"),
  "नक्तंचर": ("night", "demons"),
  "द्वार": ("door",),
  "आकाश": ("ether", "air"),
  "प्राग्": ("before", "east"),
  "उदङ्": ("north",),
  "दक्षिण": ("south", "right"),
  "संस्कार": ("sacrament",),
  "चत्वारिंश": ("forty",),
  "अधेनु": ("milch",),
  "कपाल": ("skull",),
  "मणिधनु": ("rainbow", "maṇidhanus"),
  "धेनु": ("cow",),
  "शूद्रा": ("śūdra",),
  "उत्सर्ग": ("thrown", "abandoned", "cast"),
  "उपस्पृश": ("bathe", "touch", "sip"),
  "उपस्पर्श": ("bathe", "touch", "sip"),
  "प्रक्षाल": ("wash",),
  "अन्वाध": ("deposit",),
  "निधि": ("treasure", "trove", "hidden treasure"),
  "पांसु": ("dust",),
  "वायु": ("wind",),
  "दिवा": ("day",),
  "रात्रि": ("night",),
  "अब्भक्ष": ("water alone", "subsisting on water"),
  "पुत्रिका": ("appointed daughter", "putrikā"),
  "क्षेत्रज": ("kṣetraja", "son begotten on a wife"),
  "गूढज": ("secretly born",),
  "कानीन": ("damsel",),
  "पौनर्भव": ("remarried",),
  "सहोढ": ("pregnant bride",),
  "स्वयंदत्त": ("given himself",),
  "दत्तक": ("adopted",),
  "क्रीत": ("bought",),
  "यूप": ("sacrificial post",),
  "श्मशान": ("burial-ground",),
  "सूतिका": ("confined",),
  "सद्यःशौच": ("pure at once", "immediately pure"),
  "अनाहिताग्नि": ("kindled the sacred fire", "sacred fire"),
  "दशाह": ("ten days",),
  "अन्योन्य": ("each other",),
  "अञ्जन": ("collyrium",),
  "अभ्यञ्जन": ("anoint", "ointment"),
  "दन्त": ("teeth", "teething"),
  "महोक्ष": ("bull", "ox"),
  "गोतम": ("gautama",),
  "गौतम": ("gautama",),
  "वसिष्ठ": ("vasiṣṭha",),
  "मनु": ("manu",),
  "मानव": ("mānava", "manu"),
  "हारित": ("hārīta",),
  "हारीत": ("hārīta",),
  "आपस्तम्ब": ("āpastamba",),
  "कार्पास": ("cotton",),
  "अविकृत": ("undyed",),
  "काषाय": ("dyed", "red"),
  "शाण": ("hempen",),
  "क्षौम": ("linen",),
  "चीर": ("bark",),
  "कुतप": ("woollen", "blanket"),
  "कृष्ण": ("black",),
  "रुरु": ("spotted", "deer"),
  "बस्त": ("he-goat", "goat"),
  "बैल्व": ("bilva",),
  "पालाश": ("palāśa",),
  "परिमृज": ("wipe",),
  "अभ्युक्ष": ("sprinkle",),
  "शीर्ष": ("head",),
  "मूर्ध": ("crown", "head"),
  "मूत्र": ("urine",),
  "पुरीष": ("fæces", "ordure"),
  "कामचार": ("inclinations",),
  "कामवाद": ("speech",),
  "कामभक्ष": ("eating",),
  "प्रभात": ("morning",),
  "श्लोक": ("verse",),
  "उदाहरन्ति": ("quote",),
  "सूतक": ("birth",),
  "ऐकाश्रम्य": ("one order", "studentship"),
  "वैतान": ("śrauta", "fire"),
  "अग्निष्टोम": ("agniṣṭoma",),
  "वाजपेय": ("vājapeya",),
  "तिसृ": ("three", "thrice"),
  "द्व": ("two", "twice"),
  "पञ्चदश": ("fifteen",),
  "शेष": ("remainder", "remain"),
  "पुन": ("again", "another"),
  "उद्वाह": ("marriage", "marry"),
  "रति": ("dalliance",),
  "गच्छ": ("walk", "walking", "go"),
  "अनुव्रज": ("walk after", "follow"),
  "कर्म": ("work", "deed"),
  "विज्ञाप्य": ("inform", "announce"),
  "भक्ष": ("beg", "eat", "food"),
  "चेत्": ("if", "except"),
  "गां": ("cow", "kine"),
  "आचक्ष": ("announce", "tell", "declare"),
  "वरय": ("prevent",),
  "वारय": ("prevent",),
  "बहुश्रुत": ("deeply versed", "learned in the veda"),
  "प्रसूति": ("offspring",),
  "असंकर": ("confusion",),
  "गुण": ("qualities", "merit", "excellent"),
  "हिरण्य": ("gold",),
  "सुवर्ण": ("gold",),
  "उपपति": ("another man's wife", "paramour"),
  "सद्यःश्राद्धी": ("funeral repast",),
  "अभिविनीत": ("well versed",),
  "व्यवहार": ("lawsuit", "legal procedure", "judicial", "trial", "suit", "majority"),
  "समावृत्ति": ("complete their studentship", "return"),
  "उच्छिष्ट": ("remnants", "leavings"),
  "शिल्प": ("mechanical arts", "artisan"),
  "वराह": ("boar",),
  "रसातल": ("rasatala", "nether", "subterranean"),
  "पृथिवी": ("earth",),
  "मेदिनी": ("earth",),
  "नारायण": ("narayana", "vishnu"),
  "विष्णु": ("vishnu",),
  "लक्ष्मी": ("sri", "lakshmi"),
  "शङ्ख": ("conch", "shell"),
  "चक्र": ("discus", "wheel"),
  "गदा": ("mace", "club"),
  "पद्म": ("lotus",),
  "कौस्तुभ": ("kaustubha",),
  "गरुड": ("garuda",),
  "सभा": ("court", "assembly"),
  "सभ्य": ("assessor", "member of the court"),
  "प्राड्विवाक": ("chief judge", "judge"),
  "लेखक": ("scribe", "writer", "clerk"),
  "गणक": ("accountant",),
  "अर्थी": ("plaintiff", "claimant"),
  "प्रत्यर्थी": ("defendant", "respondent"),
  "अभियोग": ("plaint", "claim", "charge"),
  "भाषा": ("plaint", "declaration"),
  "पक्ष": ("plaint", "claim", "case"),
  "प्रतिज्ञा": ("plaint", "assertion"),
  "साध्य": ("matter in dispute", "claim"),
  "क्रिया": ("proof", "trial"),
  "प्रमाण": ("proof", "evidence", "authority"),
  "युक्ति": ("reasoning", "circumstantial"),
  "हीनवा": ("prevaricating",),
  "आसेध": ("arrest", "restraint"),
  "कूट": ("false", "forged", "counterfeit"),
  "लेख्य": ("document", "written", "bond", "deed"),
  "लिखित": ("written", "document", "writing"),
  "मुद्रा": ("seal", "sealed"),
  "भुक्ति": ("possession", "enjoyment"),
  "भोग": ("possession", "enjoyment", "use"),
  "आगम": ("title", "acquisition"),
  "दिव्य": ("ordeal", "divine"),
  "धट": ("balance",),
  "तुला": ("balance", "scale"),
  "तोल": ("balance", "weigh"),
  "तप्तमाष": ("hot gold", "piece of gold"),
  "कोश": ("sacred libation", "consecrated water"),
  "विष": ("poison",),
  "उत्तमर्ण": ("creditor",),
  "अधमर्ण": ("debtor",),
  "कुसीद": ("usury", "interest", "lending"),
  "आधि": ("pledge", "mortgage"),
  "बन्धक": ("pledge", "mortgage"),
  "प्रतिभू": ("surety", "bail"),
  "निक्षेप": ("deposit",),
  "उपनिधि": ("deposit", "upanidhi"),
  "याचित": ("borrowed", "loan for use"),
  "अस्वामि": ("without ownership", "not the owner", "rightful owner"),
  "सम्भूय": ("joint", "partnership", "company", "concert"),
  "दत्त": ("gift", "given"),
  "शुश्रूष": ("service", "apprentice", "servant"),
  "भृतक": ("hired servant", "labourer"),
  "कर्मकर": ("labourer", "workman"),
  "वेतन": ("wages", "hire"),
  "शुल्क": ("tolls", "duty", "fee", "nuptial"),
  "क्रय": ("purchase", "buying"),
  "विक्रय": ("sale", "selling"),
  "सीमा": ("boundary", "boundaries"),
  "क्षेत्र": ("field", "land"),
  "सेतु": ("dike", "bridge", "embankment"),
  "पारुष्य": ("defamation", "assault", "abuse"),
  "साहस": ("heinous offence", "violence", "robbery"),
  "तस्कर": ("thief", "thieves", "robber"),
  "साहसिक": ("robber", "perpetrator"),
  "सङ्ग्रहण": ("adultery",),
  "द्यूत": ("gambling", "gaming"),
  "समाह्वय": ("betting", "prize-fighting"),
  "सभिक": ("keeper of a gaming-house",),
  "अक्ष": ("dice",),
  "प्रकीर्णक": ("miscellaneous",),
  "दाय": ("inheritance", "heritage", "share", "partition"),
  "स्त्रीधन": ("woman's property", "stridhana"),
  "पत्नी": ("wife", "widow"),
  "दौहित्र": ("daughter's son",),
  "भगिनी": ("sister",),
  "संसृष्ट": ("reunited",),
  "अध्येतव्य": ("studied",),
  "धारण": ("borne in mind",),
  "श्राव्य": ("recited",),
  "श्रोतव्य": ("listened",),
  "तृण": ("grass", "meadow"),
  "बन्धनागार": ("stable",),
  "तुष": ("husks",),
  "हेमन्त": ("winter",),
  "वर्षासु": ("rainy", "rain"),
  "शरद्": ("autumn",),
  "अनिच्छ": ("against her will", "unwilling"),
  "सुप्त": ("sleeping", "asleep"),
  "मद्य": ("spirituous liquor", "intoxicating", "liquor"),
  "छद्म": ("false pretences", "fraud"),
  "चक्षूराग": ("exchanges looks", "looks"),
  "स्मित": ("smiling",),
  "अपाङ्ग": ("winking",),
  "गन्ध": ("perfumes", "scent"),
  "माल्य": ("garland", "garlands"),
  "शाय्या": ("bed",),
  "आसन": ("seat", "sitting"),
  "क्रीडा": ("dallying", "sport"),
  "चुम्बन": ("kissing",),
  "आलिङ्गन": ("embracing",),
  "नासा": ("nose",),
  "ओष्ठ": ("lip", "lips"),
  "कर्ण": ("ear", "ears"),
  "छिन्न": ("cut off",),
  "सङ्ग्रह": ("adultery",),
  "वाग्दण्ड": ("admonition",),
  "धिग्दण्ड": ("reproof",),
  "वध": ("death", "corporal punishment", "capital punishment"),
  "चतुर्दश": ("fourteen",),
  "ललाट": ("forehead",),
  "अङ्क": ("branded", "brand", "mark"),
  "धान्य": ("grain", "corn"),
  "ग्रीष्म": ("hot season", "summer"),
  "राजमार्ग": ("high road", "highway"),
  "दुःखित": ("suffering",),
  "अदान्त": ("untrained",),
  "वापी": ("well", "wells", "pond"),
  "कूप": ("well", "wells", "pit"),
  "तडाग": ("tank", "tanks", "pool", "pools"),
  "वृक्ष": ("tree", "trees"),
  "आराम": ("garden", "gardens"),
  "सामन्त": ("neighbour", "neighbours"),
  "गवाक्ष": ("window",),
  "प्रणाली": ("watercourse",),
  "वणिक्": ("trader", "traders", "merchant", "merchants"),
  "पण्य": ("trade", "merchandise", "goods"),
  "लाभ": ("gain", "profit"),
  "व्यय": ("expense", "outlay"),
  "क्षय": ("loss", "diminution"),
  "अंश": ("share", "shares", "part"),
  "प्रमी": ("die", "dead", "death"),
  "ग्राम": ("village", "villagers"),
  "श्रेणि": ("company", "companies", "guild"),
  "गण": ("association", "associations"),
  "सङ्केत": ("compact", "agreement"),
  "समय": ("compact", "agreement"),
  "अनाथ": ("helpless",),
  "दरिद्र": ("poor", "indigent"),
  "कितव": ("gambler", "gamblers"),
  "वैद्य": ("quack", "physician", "physicians"),
  "उत्कोच": ("bribe", "bribes"),
  "सन्धि": ("housebreaker", "housebreakers"),
  "शूल": ("impaled", "stake"),
  "दाह": ("burned", "burn"),
  "दह": ("burned", "burn"),
  "नर्त": ("dancer", "dancers", "singer"),
  "द्वन्द्व": ("prize-fight", "single combat"),
  "युद्ध": ("fight", "combat"),
  "आज्ञा": ("order", "command", "mandate"),
  "मनो": ("manu",),
  "मन्व": ("manu",),
  "स्मृति": ("smriti",),
  "पण": ("wager", "bet", "betting", "stake", "stakes", "pana", "panas"),
  "धनदण्ड": ("fine", "amercement"),
  "जीव": ("life", "alive", "living"),
  "पैतामह": ("grandfather", "ancestral"),
  "तैल": ("oil",),
  "स्मारित": ("reminded",),
  "यदृच्छा": ("spontaneous",),
  "पतिव्रता": ("devoted to her husband",),
  "गूढ": ("secret", "secretly"),
  "शशशृङ्ग": ("hare's horn", "horn of a hare"),
  "जय": ("victory", "gained", "decree"),
  "पराजय": ("defeat", "loses", "defeated"),
  "न्यास": ("deposit",),
  "असंस्कृत": ("initiation", "initiated"),
  "दिवास्वप्न": ("sleeping by day",),
  "रौप्य": ("silver",),
}

_STOP_LEX_STEMS = frozenset({"न ", "वा", "एके", "अपरे", "एवम्", "तथा", "पूर्व", "उत्तर", "अन्यत्र", "चेत्"})


@dataclasses.dataclass(frozen=True)
class SanskritCluster:
  """One root-text sūtra cluster to pair with translation blocks."""

  idx: int
  sutra_num: int | None
  sanskrit_text: str
  hint_text: str = ""


@dataclasses.dataclass(frozen=True)
class BuhlerUnit:
  """One pre-segmented Bühler sūtra item loaded from static Markdown."""

  file_num: int
  label: str
  scoped_body: str
  plain_text: str


@dataclasses.dataclass(frozen=True)
class AlignedStep:
  """One emitted action produced by :func:`align_buhler_to_clusters`."""

  cluster_indices: tuple[int, ...]
  buhler_bodies: tuple[str, ...]
  buhler_labels: tuple[str, ...]


def to_dev_digits(n: int, *, width: int = 0) -> str:
  """Format integer ``n`` in Devanāgarī digits (optionally zero-padded)."""
  s = f"{n:0{width}d}" if width > 0 else str(n)
  return s.translate(_DEV_DIGITS)


def strip_frontmatter(text: str) -> tuple[str, str]:
  """Split leading TOML/YAML frontmatter from Markdown body."""
  m = _FRONTMATTER_RE.match(text or "")
  if not m:
    return "", text or ""
  return text[: m.end()], text[m.end() :]


def scope_footnote_ids(body: str, scope_prefix: str) -> str:
  """Prefix every ``[^id]`` ref and ``[^id]:`` definition inside ``body`` with ``scope_prefix``.

  Prevents cross-sūtra and cross-chapter ID collisions when per-sūtra files
  with local ``[^1]`` numbering are combined into a single chapter file, then
  places each definition near its paragraph via ``define_footnotes_near_use``.
  """
  if not body or "[^" not in body:
    return (body or "").strip()

  pref = f"{scope_prefix}_"

  def _rename_ref(m):
    fid = m.group(1).strip()
    if fid.startswith(pref):
      return f"[^{fid}]"
    return f"[^{pref}{fid}]"

  def _rename_def(m):
    fid = m.group("id").strip()
    target = fid if fid.startswith(pref) else f"{pref}{fid}"
    return f"[^{target}]:{m.group('content')}"

  scoped = regex.sub(footnote_helper.DEFINITION_PATTERN, _rename_def, body.strip())
  scoped = regex.sub(footnote_helper.REF_PATTERN, _rename_ref, scoped)
  return footnote_helper.define_footnotes_near_use(scoped, preserve_ids=True).strip()


def _extract_defs_and_clean_prose(scoped_body: str) -> tuple[str, dict[str, str]]:
  """Separate ``[^id]: ...`` definitions from prose and preserve original line wraps."""
  defs: dict[str, str] = {}
  spans: list[tuple[int, int]] = []
  for m in regex.finditer(footnote_helper.DEFINITION_PATTERN, scoped_body):
    fid = m.group("id").strip()
    defs[fid] = m.group(0).strip()
    spans.append(m.span())
  if not spans:
    return scoped_body.strip(), defs
  parts: list[str] = []
  pos = 0
  for s, e in spans:
    parts.append(scoped_body[pos:s])
    pos = e
  parts.append(scoped_body[pos:])
  prose = regex.sub(r"\n{3,}", "\n\n", "".join(parts)).strip()
  return prose, defs


def _lex_score_for_chunk(core: str, chunk: str) -> int:
  low = chunk.lower()
  return sum(1 for skt, ens in DHARMA_LEXICON.items() if skt in core and any(t in low for t in ens))


def _refine_split_chunks(cores: list[str], raw_chunks: list[str]) -> list[str]:
  chunks = list(raw_chunks)
  # Snap boundaries away from mid-phrase parentheticals (e.g. `on | (the occasion of)`)
  for k in range(len(chunks) - 1):
    nxt = chunks[k + 1].lstrip()
    cur = chunks[k].rstrip()
    if nxt.startswith("(") and not regex.match(r"^\((?:and|or|also|but|if|for|except)\b", nxt, regex.IGNORECASE):
      if cur and cur[-1] not in ",;.!?:\"'" :
        m_comma = list(regex.finditer(r"[,;]\s+", cur))
        if m_comma:
          split_at = m_comma[-1].end()
          left_new = cur[:split_at].strip()
          if len(regex.findall(r"[A-Za-z]+", left_new)) >= 2:
            chunks[k] = left_new
            chunks[k + 1] = (cur[split_at:] + " " + nxt).strip()
    # Slide comma clause left if it matches core k better than core k+1 (e.g. `and to beg,`)
    nxt_s = chunks[k + 1].lstrip()
    m_lead = regex.match(r"^([^,;]+[,;])\s+(.+)$", nxt_s, flags=regex.DOTALL)
    if m_lead:
      lead_clause, tail_rest = m_lead.group(1).strip(), m_lead.group(2).strip()
      if len(regex.findall(r"[A-Za-z]+", tail_rest)) >= 2:
        sc_cur_k = _lex_score_for_chunk(cores[k], lead_clause)
        sc_nxt_k = _lex_score_for_chunk(cores[k + 1], lead_clause)
        if sc_cur_k > sc_nxt_k:
          chunks[k] = (chunks[k].rstrip() + " " + lead_clause).strip()
          chunks[k + 1] = tail_rest
  return chunks


def split_translation_for_paired_sutras(cores: list[str], scoped_body: str) -> list[str]:
  """Split one combined Bühler block across ``len(cores)`` Sanskrit sūtras when splittable.

  Strips leading sūtra number prefixes (e.g. ``26. ``) before boundary splitting
  so a bare numeral is never emitted as a fragment chunk, then re-attaches the
  prefix to the first non-empty chunk and binds only referenced footnote
  definitions inside each chunk via ``define_footnotes_near_use``.
  """
  if len(cores) <= 1:
    return [scoped_body.strip()]
  prose, defs = _extract_defs_and_clean_prose(scoped_body)
  lead_m = regex.match(r"^(\s*\d+[a-z]?\.\s*)", prose)
  lead_prefix = lead_m.group(1) if lead_m else ""
  body_no_num = prose[len(lead_prefix) :] if lead_prefix else prose

  raw_chunks = _refine_split_chunks(cores, align_cores_to_formatted_translation(cores, body_no_num))
  min_words = [len(regex.findall(r"[A-Za-z]+", c)) for c in raw_chunks]
  if any(w < 2 for w in min_words):
    return [scoped_body.strip()] + [""] * (len(cores) - 1)

  if lead_prefix:
    raw_chunks[0] = lead_prefix + raw_chunks[0].lstrip()

  out: list[str] = []
  used_defs: set[str] = set()
  for chunk in raw_chunks:
    chunk_s = chunk.strip()
    refs = list(dict.fromkeys(r.strip() for r in regex.findall(footnote_helper.REF_PATTERN, chunk_s)))
    local_defs = []
    for rid in refs:
      if rid in defs:
        local_defs.append(defs[rid])
        used_defs.add(rid)
    if local_defs:
      combined = chunk_s + "\n\n" + "\n\n".join(local_defs)
      out.append(footnote_helper.define_footnotes_near_use(combined, preserve_ids=True).strip())
    else:
      out.append(chunk_s)

  orphan_defs = [d for fid, d in defs.items() if fid not in used_defs]
  if orphan_defs:
    target_idx = 0
    out[target_idx] = footnote_helper.define_footnotes_near_use(
      out[target_idx] + "\n\n" + "\n\n".join(orphan_defs),
      preserve_ids=True,
    ).strip()
  return out


def _plain_en_for_scoring(scoped_body: str) -> str:
  prose, defs = _extract_defs_and_clean_prose(scoped_body)
  # Strip footnote ref markers for clean word matching, while keeping any sanskrit terms in short defs?
  # Keep prose primarily so footnote citations of other works (Manu/Apastamba) don't pollute matching.
  clean = regex.sub(footnote_helper.REF_PATTERN, "", prose)
  clean = regex.sub(r"^\s*\d+[a-z]?\.\s*", "", clean).strip()
  return clean or " ".join(defs.values())


@dataclasses.dataclass(frozen=True)
class _ClusterFeats:
  skt_chars: int
  core_lex: frozenset[int]
  hint_lex: frozenset[int]
  core_slp: str
  hint_slp: str
  sutra_num: int | None


@dataclasses.dataclass(frozen=True)
class _BuhlerFeats:
  file_num: int
  en_chars: int
  prose_lex: frozenset[int]
  all_lex: frozenset[int]
  prose_stems4: tuple[str, ...]
  all_stems5: tuple[str, ...]
  clause_count: int
  soft_clause_count: int
  has_split_note: bool


_LEX_ITEMS = tuple(DHARMA_LEXICON.items())
_CONTENT_LEX_INDICES = frozenset(idx for idx, (skt, _) in enumerate(_LEX_ITEMS) if skt not in _STOP_LEX_STEMS)


def _precompute_cluster_feats(cluster: SanskritCluster) -> _ClusterFeats:
  surf = _clean_sanskrit_surface(cluster.sanskrit_text)
  hint_surf = _clean_sanskrit_surface(cluster.hint_text) if cluster.hint_text else ""
  skt_chars = max(5, len(regex.sub(r"\s+", "", surf)))
  core_lex = frozenset(
    idx for idx, (skt_stem, _) in enumerate(_LEX_ITEMS) if skt_stem in surf or skt_stem in cluster.sanskrit_text
  )
  hint_lex = (
    frozenset(idx for idx, (skt_stem, _) in enumerate(_LEX_ITEMS) if skt_stem in hint_surf or skt_stem in cluster.hint_text)
    if hint_surf
    else frozenset()
  )
  core_slp = sanscript.transliterate(surf, sanscript.DEVANAGARI, sanscript.SLP1)
  hint_slp = sanscript.transliterate(hint_surf, sanscript.DEVANAGARI, sanscript.SLP1) if hint_surf else ""
  return _ClusterFeats(
    skt_chars=skt_chars,
    core_lex=core_lex,
    hint_lex=hint_lex,
    core_slp=core_slp,
    hint_slp=hint_slp,
    sutra_num=cluster.sutra_num,
  )


def _precompute_buhler_feats(unit: BuhlerUnit) -> _BuhlerFeats:
  en_clean = (unit.plain_text or "").strip()
  en_low = en_clean.lower()
  all_low = (unit.scoped_body or en_clean).lower()
  prose_lex = frozenset(idx for idx, (_, en_terms) in enumerate(_LEX_ITEMS) if any(t in en_low for t in en_terms))
  all_lex = frozenset(idx for idx, (_, en_terms) in enumerate(_LEX_ITEMS) if any(t in all_low for t in en_terms))
  prose_stems4 = tuple(dict.fromkeys(slp[:4] for _, slp in _iast_slp1_tokens(en_clean.split())))
  all_stems5 = tuple(dict.fromkeys(slp[:5] for _, slp in _iast_slp1_tokens((unit.scoped_body or en_clean).split())))
  # Count distinct real clause/sentence boundaries (plain_text already has leading sūtra num stripped)
  clauses = [c for c in regex.split(r"[;?!]|(?<!\d)\.\s+", en_clean) if len(regex.findall(r"[A-Za-z]+", c)) >= 2]
  no_paren = regex.sub(r"\((?!and\)|or\))[^)]*\)", "", en_clean)
  soft_clauses = [c for c in regex.split(r"[;?!,]|(?<!\d)\.\s+", no_paren) if len(regex.findall(r"[A-Za-z]+", c)) >= 2]
  return _BuhlerFeats(
    file_num=unit.file_num,
    en_chars=len(en_clean),
    prose_lex=prose_lex,
    all_lex=all_lex,
    prose_stems4=prose_stems4,
    all_stems5=all_stems5,
    clause_count=max(1, len(clauses)),
    soft_clause_count=max(1, len(clauses), len(soft_clauses)),
    has_split_note=("separate sūtra" in all_low or "divided into two" in all_low or "two sūtra" in all_low),
  )


def _score_feats_pair(
  cf: _ClusterFeats,
  b_slice: tuple[_BuhlerFeats, ...],
  *,
  rel_pos_skt: float,
  rel_pos_en: float,
  trust_sutra_numbers: bool = True,
) -> float:
  """O(1)-per-token DP similarity score using precomputed Sanskrit/English features."""
  en_chars = sum(bf.en_chars for bf in b_slice) + max(0, len(b_slice) - 1)
  if en_chars <= 0:
    return -10.0

  score = 0.0
  b_nums = tuple(bf.file_num for bf in b_slice)
  if trust_sutra_numbers and cf.sutra_num is not None and b_nums:
    if cf.sutra_num in b_nums:
      score += 1.5
    elif min(abs(cf.sutra_num - b) for b in b_nums) <= 1:
      score += 0.4

  if len(b_slice) == 1:
    prose_lex = b_slice[0].prose_lex
    all_lex = b_slice[0].all_lex
    stems4 = b_slice[0].prose_stems4
    stems5 = b_slice[0].all_stems5
  else:
    p_set: set[int] = set()
    a_set: set[int] = set()
    s4: list[str] = []
    s5: list[str] = []
    for bf in b_slice:
      p_set |= bf.prose_lex
      a_set |= bf.all_lex
      s4.extend(bf.prose_stems4)
      s5.extend(bf.all_stems5)
    prose_lex = frozenset(p_set)
    all_lex = frozenset(a_set)
    stems4 = tuple(dict.fromkeys(s4))
    stems5 = tuple(dict.fromkeys(s5))

  core_hits = len(cf.core_lex & prose_lex)
  hint_only_hits = len((cf.hint_lex - cf.core_lex) & all_lex) if cf.hint_lex else 0
  score += 2.4 * core_hits + 0.5 * hint_only_hits
  if core_hits == 0 and cf.skt_chars >= 20:
    score -= 0.5

  for s in stems4:
    if s in cf.core_slp:
      score += 3.0
    elif cf.hint_slp and s in cf.hint_slp:
      score += 1.2
  if cf.hint_slp:
    for s in stems5:
      if s in cf.core_slp:
        score += 1.6
      elif s in cf.hint_slp:
        score += 0.9

  expected_en = 2.4 * cf.skt_chars + 18.0
  score -= 2.4 * abs(math.log((en_chars + 18.0) / expected_en))
  score -= 3.2 * abs(rel_pos_skt - rel_pos_en)
  return score


def _score_skt_en_pair(
  cluster: SanskritCluster,
  en_text: str,
  *,
  buhler_nums: tuple[int, ...],
  rel_pos_skt: float,
  rel_pos_en: float,
  trust_sutra_numbers: bool = True,
  full_en_with_notes: str = "",
) -> float:
  """Score similarity between Sanskrit sūtra text and candidate English Bühler slice."""
  cf = _precompute_cluster_feats(cluster)
  bf = _precompute_buhler_feats(
    BuhlerUnit(
      file_num=buhler_nums[0] if buhler_nums else 0,
      label="",
      scoped_body=full_en_with_notes or en_text,
      plain_text=en_text,
    )
  )
  return _score_feats_pair(
    cf,
    (bf,),
    rel_pos_skt=rel_pos_skt,
    rel_pos_en=rel_pos_en,
    trust_sutra_numbers=trust_sutra_numbers,
  )


def _align_via_exact_numbers_and_local_swaps(
  clusters: list[SanskritCluster],
  buhlers: list[BuhlerUnit],
) -> list[AlignedStep] | None:
  """Align when Sanskrit sūtra numbers follow Bühler numbering closely (e.g. Vasiṣṭha).

  Handles 1:1 matching even across local transpositions (e.g. Ch 06 24/25, 27/28),
  provided all matched numbers are unique in Sanskrit or clearly identifiable.
  """
  s_nums = [c.sutra_num for c in clusters]
  if any(n is None for n in s_nums):
    return None
  b_by_num = {b.file_num: b for b in buhlers}
  if len(b_by_num) != len(buhlers):
    return None
  overlap = sum(1 for n in s_nums if n in b_by_num)
  if len(clusters) == len(buhlers) and overlap == len(buhlers) and len(set(s_nums)) == len(s_nums):
    steps: list[AlignedStep] = []
    for c in clusters:
      b = b_by_num[c.sutra_num]  # type: ignore[index]
      steps.append(
        AlignedStep(
          cluster_indices=(c.idx,),
          buhler_bodies=(b.scoped_body,),
          buhler_labels=(b.label,),
        )
      )
    return steps
  return None


def align_buhler_to_clusters(
  clusters: list[SanskritCluster],
  buhlers: list[BuhlerUnit],
  *,
  trust_sutra_numbers: bool = True,
) -> list[AlignedStep]:
  """Align ``buhlers`` monotonically onto ``clusters``.

  When ``trust_sutra_numbers=True`` and chapter numbers match cleanly 1-to-1
  (even under minor local swaps), pairs by sūtra number directly. Otherwise solves
  global monotonic DP allowing:
  - 1:1 cluster<->Bühler
  - 1:k cluster<-consecutive k Bühler units (k in 2..4)
  - 2:1 consecutive 2 clusters<-1 combined Bühler unit
  - 0:1 Sanskrit cluster without matching Bühler unit
  - 1:0 Bühler-only unit(s) absent from Sanskrit edition, emitted monotonically in place
  """
  if not clusters and not buhlers:
    return []
  if trust_sutra_numbers:
    exact = _align_via_exact_numbers_and_local_swaps(clusters, buhlers)
    if exact is not None:
      return exact

  m = len(clusters)
  n = len(buhlers)

  # When there are duplicate/out-of-order numbers like Vasiṣṭha Ch 06 (25, 25, 24, 26, 28, 27)
  # or Ch 20 (18, 1..47), pick exact unique numbers across local swaps using lexical score.
  raw_s_nums = [c.sutra_num for c in clusters if c.sutra_num is not None]
  has_dup_snums = len(raw_s_nums) != len(set(raw_s_nums))
  if trust_sutra_numbers and has_dup_snums and m > n and m - n <= 2:
    b_by_num = {b.file_num: b for b in buhlers}
    all_b_present = all(fn in {c.sutra_num for c in clusters} for fn in b_by_num)
    if all_b_present and m - n == 1:
      chosen_cluster_for_b: dict[int, int] = {}
      from collections import defaultdict

      cands_for_num: dict[int, list[SanskritCluster]] = defaultdict(list)
      for c in clusters:
        if c.sutra_num is not None:
          cands_for_num[c.sutra_num].append(c)
      ok = True
      for b in buhlers:
        cands = cands_for_num.get(b.file_num, [])
        if not cands:
          ok = False
          break
        if len(cands) == 1:
          chosen_cluster_for_b[cands[0].idx] = b.file_num
        else:
          best_c = max(
            cands,
            key=lambda c: _score_skt_en_pair(
              c,
              b.plain_text,
              buhler_nums=(b.file_num,),
              rel_pos_skt=c.idx / max(1, m),
              rel_pos_en=(b.file_num - 1) / max(1, n),
              trust_sutra_numbers=True,
            ),
          )
          chosen_cluster_for_b[best_c.idx] = b.file_num
      if ok and len(chosen_cluster_for_b) == n:
        return [
          AlignedStep(
            cluster_indices=(c.idx,),
            buhler_bodies=(b_by_num[chosen_cluster_for_b[c.idx]].scoped_body,)
            if c.idx in chosen_cluster_for_b
            else (),
            buhler_labels=(b_by_num[chosen_cluster_for_b[c.idx]].label,)
            if c.idx in chosen_cluster_for_b
            else (),
          )
          for c in clusters
        ]

  c_feats = [_precompute_cluster_feats(c) for c in clusters]
  b_feats = [_precompute_buhler_feats(b) for b in buhlers]
  # Precompute spans of 2..6 combined Sanskrit clusters (max_k_s) for multi-sūtra Bühler merges
  max_k_s = 6
  span_feats: dict[tuple[int, int], _ClusterFeats] = {}
  for s_k in range(2, min(max_k_s, m) + 1):
    for i in range(m - s_k + 1):
      span_feats[(i, s_k)] = _precompute_cluster_feats(
        SanskritCluster(
          idx=clusters[i].idx,
          sutra_num=clusters[i].sutra_num,
          sanskrit_text=" ".join(clusters[i + off].sanskrit_text for off in range(s_k)),
          hint_text=" ".join(clusters[i + off].hint_text for off in range(s_k) if clusters[i + off].hint_text).strip(),
        )
      )

  neg_inf = -1e9
  dp = [[neg_inf] * (n + 1) for _ in range(m + 1)]
  back: list[list[tuple[int, int] | None]] = [[None] * (n + 1) for _ in range(m + 1)]
  dp[0][0] = 0.0

  skip_s_pen = -3.8
  skip_b_pen = -3.6
  merge_b_pen = 2.4
  split_s_pen = 2.6

  s_num_set = {c.sutra_num for c in clusters if c.sutra_num is not None}

  for i in range(m + 1):
    for j in range(n + 1):
      cur = dp[i][j]
      if cur <= neg_inf / 2:
        continue

      # 1. Skip one Sanskrit cluster (no Bühler counterpart)
      if i + 1 <= m:
        pen = skip_s_pen
        c = clusters[i]
        if trust_sutra_numbers and c.sutra_num is not None:
          next_b_num = buhlers[j].file_num if j < n else None
          if next_b_num is not None and c.sutra_num != next_b_num and c.sutra_num not in {b.file_num for b in buhlers}:
            pen += 2.4
        cand = cur + pen
        if cand > dp[i + 1][j]:
          dp[i + 1][j] = cand
          back[i + 1][j] = (i, j)

      # 2. Skip one Bühler item (omitted in Sanskrit edition, e.g. Vasiṣṭha 23.14..23)
      if j + 1 <= n:
        pen = skip_b_pen
        b = buhlers[j]
        if trust_sutra_numbers and b.file_num not in s_num_set:
          if i == m or (clusters[i].sutra_num is not None and b.file_num < clusters[i].sutra_num):
            pen = -0.4
          else:
            pen = -1.2
        elif trust_sutra_numbers and i == m:
          pen += 1.0
        cand = cur + pen
        if cand > dp[i][j + 1]:
          dp[i][j + 1] = cand
          back[i][j + 1] = (i, j)

      # 3. 1 Sanskrit <- k Bühler (k = 1..4)
      if i + 1 <= m:
        cf = c_feats[i]
        rel_s = i / max(1, m)
        for k in range(1, min(5, n - j + 1)):
          b_slice_f = tuple(b_feats[j : j + k])
          if trust_sutra_numbers and k > 1 and any(bf.file_num not in s_num_set for bf in b_slice_f):
            continue
          rel_e = (j + 0.5 * (k - 1)) / max(1, n)
          sc = _score_feats_pair(
            cf,
            b_slice_f,
            rel_pos_skt=rel_s,
            rel_pos_en=rel_e,
            trust_sutra_numbers=trust_sutra_numbers,
          )
          if trust_sutra_numbers and k == 1 and b_slice_f[0].file_num not in s_num_set:
            sc -= 2.5
          if k > 1:
            sc -= merge_b_pen * (k - 1)
          cand = cur + sc
          if cand > dp[i + 1][j + k]:
            dp[i + 1][j + k] = cand
            back[i + 1][j + k] = (i, j)

      # 4. s_k Sanskrit <- 1 Bühler combined unit (s_k = 2..6 when Bühler has >= s_k clauses)
      if j + 1 <= n:
        bf = b_feats[j]
        max_here = min(max_k_s, max(bf.clause_count, bf.soft_clause_count), m - i)
        for s_k in range(2, max_here + 1):
          sc = _score_feats_pair(
            span_feats[(i, s_k)],
            (bf,),
            rel_pos_skt=(i + 0.5 * (s_k - 1)) / max(1, m),
            rel_pos_en=j / max(1, n),
            trust_sutra_numbers=trust_sutra_numbers,
          )
          if s_k == 2 and bf.has_split_note:
            sc += 2.2
          elif bf.clause_count >= s_k:
            sc += 0.7 * (s_k - 1)
          elif not bf.has_split_note:
            sc -= 1.0 * (s_k - bf.clause_count)
          # Reward individual components hitting non-stop content in this Bühler unit; guard long unrelated hijacks
          for off in range(s_k):
            comp = c_feats[i + off]
            has_content_hit = bool(comp.core_lex & bf.all_lex & _CONTENT_LEX_INDICES) or any(
              s in comp.core_slp for s in bf.all_stems5
            )
            if has_content_hit:
              sc += 0.8
            elif comp.skt_chars >= 28 or not bf.has_split_note:
              sc -= 4.0
          cand = cur + sc - split_s_pen * (s_k - 1)
          if cand > dp[i + s_k][j + 1]:
            dp[i + s_k][j + 1] = cand
            back[i + s_k][j + 1] = (i, j)

  # Backtrack transitions
  transitions: list[tuple[tuple[int, int], tuple[int, int]]] = []
  ci, cj = m, n
  while ci > 0 or cj > 0:
    prev = back[ci][cj]
    assert prev is not None, f"DP backtrack stalled at ({ci}, {cj})"
    transitions.append((prev, (ci, cj)))
    ci, cj = prev
  transitions.reverse()

  steps: list[AlignedStep] = []
  t_idx = 0
  while t_idx < len(transitions):
    (pi, pj), (ni, nj) = transitions[t_idx]
    di, dj = ni - pi, nj - pj
    if di == 0 and dj == 1:
      # Coalesce adjacent Bühler-only steps cleanly in order
      b_bodies = [buhlers[pj].scoped_body]
      b_labels = [buhlers[pj].label]
      while t_idx + 1 < len(transitions):
        (pi2, pj2), (ni2, nj2) = transitions[t_idx + 1]
        if ni2 - pi2 == 0 and nj2 - pj2 == 1:
          b_bodies.append(buhlers[pj2].scoped_body)
          b_labels.append(buhlers[pj2].label)
          t_idx += 1
        else:
          break
      steps.append(
        AlignedStep(
          cluster_indices=(),
          buhler_bodies=tuple(b_bodies),
          buhler_labels=tuple(b_labels),
        )
      )
    elif di == 1 and dj == 0:
      steps.append(AlignedStep(cluster_indices=(pi,), buhler_bodies=(), buhler_labels=()))
    elif di == 1 and dj >= 1:
      b_slice = buhlers[pj:nj]
      merged = "\n\n".join(b.scoped_body for b in b_slice)
      steps.append(
        AlignedStep(
          cluster_indices=(pi,),
          buhler_bodies=(merged,),
          buhler_labels=tuple(b.label for b in b_slice),
        )
      )
    elif di >= 2 and dj == 1:
      parts = split_translation_for_paired_sutras(
        [clusters[pi + off].sanskrit_text for off in range(di)],
        buhlers[pj].scoped_body,
      )
      lbl = buhlers[pj].label
      for off in range(di):
        steps.append(
          AlignedStep(
            cluster_indices=(pi + off,),
            buhler_bodies=(parts[off],) if parts[off] else (),
            buhler_labels=(lbl,) if parts[off] else (),
          )
        )
    else:
      raise RuntimeError(f"Unexpected DP transition delta ({di}, {dj})")
    t_idx += 1
  return steps


def load_buhler_chapter_units(buhler_ch_dir: str | Path, chapter_num: int) -> list[BuhlerUnit]:
  """Load ordered ``01.md..NN.md`` Bühler files for ``chapter_num`` with scoped footnotes."""
  ch_path = Path(buhler_ch_dir)
  if not ch_path.is_dir():
    return []
  files = sorted(
    (
      p
      for p in ch_path.glob("*.md")
      if p.name != "_index.md" and regex.fullmatch(r"\d+", p.stem)
    ),
    key=lambda p: (int(p.stem), p.stem),
  )
  units: list[BuhlerUnit] = []
  for p in files:
    raw = p.read_text(encoding="utf-8")
    _, body = strip_frontmatter(raw)
    scoped = scope_footnote_ids(body, scope_prefix=f"b_{chapter_num:02d}_{p.stem}")
    units.append(
      BuhlerUnit(
        file_num=int(p.stem),
        label=p.stem,
        scoped_body=scoped,
        plain_text=_plain_en_for_scoring(scoped),
      )
    )
  return units


def parse_vasistha_chapters(raw_text: str) -> tuple[str, list[dict]]:
  """Parse bare Vasiṣṭha Dharmasūtra Markdown into credits + 30 structured chapters."""
  _, body = strip_frontmatter(raw_text)
  m_credits = regex.search(
    r"^\s*<details[^>]*>\s*<summary>विस्तारः[^<]*</summary>.*?</details>",
    body,
    flags=regex.DOTALL,
  )
  credits_block = m_credits.group(0).strip() if m_credits else ""
  rest = body[m_credits.end() :] if m_credits else body

  colophons = list(regex.finditer(r"(?m)^.*इति वासिष्ठधर्मशास्त्र[^\n]*$", rest))
  if len(colophons) != 30:
    raise ValueError(f"Expected 30 Vasiṣṭha chapter colophons, found {len(colophons)}")

  chapters: list[dict] = []
  prev_end = 0
  for ch_idx, col_m in enumerate(colophons, 1):
    ch_slice = rest[prev_end : col_m.start()]
    prev_end = col_m.end()
    preamble_lines: list[str] = []
    cur: list[str] = []
    units: list[tuple[int, str]] = []
    seen_first = False
    for line in ch_slice.splitlines():
      s = line.strip()
      if not s:
        continue
      if ch_idx == 1 and not seen_first and s == "अथ श्रीवासिष्ठधर्मशास्त्रं प्रारभ्यते":
        preamble_lines.append(s)
        continue
      cur.append(s)
      num_m = regex.search(r"(?:^|(?<=[\s।॥]))([०-९]+)$", s)
      if num_m:
        seen_first = True
        num = int(num_m.group(1).translate(_ASCII_DIGITS))
        units.append((num, "  \n".join(cur)))
        cur = []
    leftover = "\n".join(cur).strip()
    if leftover:
      raise ValueError(f"Unparsed trailing text in Vasiṣṭha Ch {ch_idx:02d}: {leftover!r}")
    trailing = rest[prev_end:].strip() if ch_idx == 30 else ""
    chapters.append(
      {
        "chapter": ch_idx,
        "preamble": "\n".join(preamble_lines).strip(),
        "units": units,
        "colophon": col_m.group(0).strip(),
        "trailing": trailing,
      }
    )
  return credits_block, chapters


def render_vasistha_chapter(
  chapter_info: dict,
  buhler_units: list[BuhlerUnit],
) -> tuple[str, list[AlignedStep]]:
  """Render one Vasiṣṭha chapter Markdown file with ``विश्वास-प्रस्तुतिः`` and ``सर्वाष् टीकाः``."""
  ch_idx: int = chapter_info["chapter"]
  ch_dev = to_dev_digits(ch_idx, width=2)
  raw_units: list[tuple[int, str]] = chapter_info["units"]
  clusters = [
    SanskritCluster(idx=i, sutra_num=num, sanskrit_text=txt)
    for i, (num, txt) in enumerate(raw_units)
  ]
  steps = align_buhler_to_clusters(clusters, buhler_units, trust_sutra_numbers=True)

  parts: list[str] = [f'+++\ntitle = "{ch_dev}"\n\n+++']
  if chapter_info.get("preamble"):
    parts.append(chapter_info["preamble"])

  seen_clusters: set[int] = set()
  for step in steps:
    if not step.cluster_indices:
      # Bühler-only sūtra(s) absent from this Sanskrit recension
      joined = "\n\n".join(step.buhler_bodies)
      tikah = (
        f"<details><summary>सर्वाष् टीकाः</summary>\n\n"
        f"<details><summary>Bühler</summary>\n\n{joined}\n</details>\n"
        f"</details>"
      )
      parts.append(tikah)
      continue

    for c_idx in step.cluster_indices:
      seen_clusters.add(c_idx)
      num, skt_text = raw_units[c_idx]
      # Format title ID nicely: handle opening unnumbered summary in Ch 20 (`num=18` before `1`) cleanly
      if ch_idx == 20 and c_idx == 0 and num == 18:
        vid_dev = f"{to_dev_digits(ch_idx)}.०"
      else:
        vid_dev = f"{to_dev_digits(ch_idx)}.{to_dev_digits(num)}"
      incipit = commentary_helper.extract_prastuti_incipit(skt_text)
      vp_title = f"विश्वास-प्रस्तुतिः - {vid_dev} {incipit}".strip()
      parts.append(f"<details open><summary>{vp_title}</summary>\n\n{skt_text}\n</details>")

      inner: list[str] = []
      if step.buhler_bodies:
        inner.append(f"<details><summary>Bühler</summary>\n\n{step.buhler_bodies[0]}\n</details>")
      inner.append(f"<details><summary>मूलम्</summary>\n\n{skt_text}\n</details>")
      inner_joined = "\n\n".join(inner)
      parts.append(f"<details><summary>सर्वाष् टीकाः</summary>\n\n{inner_joined}\n</details>")

  assert len(seen_clusters) == len(raw_units), f"Missing Sanskrit clusters in Ch {ch_idx:02d}"
  parts.append(f"**{chapter_info['colophon']}**")
  if chapter_info.get("trailing"):
    parts.append(f"**{chapter_info['trailing']}**")
  return "\n\n".join(parts) + "\n", steps


def _is_gautama_structural_line(line: str) -> bool:
  s = line.strip()
  return s.startswith(
    (
      "**अथ ",
      "**तत्र ",
      "**[तत्र",
      "**इति ",
      "**प्रथमः ",
      "**प्रथमप्रश्ने",
      "**द्वितीयः ",
      "**द्वितीयप्रश्ने",
      "**तृतीयः ",
      "**तृतीयप्रश्ने",
      "**नवमो ",
      "**समाप्त",
      "**--",
    )
  )


def _split_embedded_sutras_in_text(text: str) -> list[tuple[str, str, str]]:
  """Split bare text or Haradatta prose around embedded ``**SUTRA ॥ ch।n ॥**`` lines.

  Returns list of ``("HEAD_HARADATTA" | "CLUSTER", sutra_or_empty, haradatta_body)``.
  """
  emb_re = regex.compile(
    r"(?m)^[ \t>]*\*\*[ \t]*([^\n*]+?(?:\n[ \t>]*[^\n*]+?)*\s*॥\s*[०-९]+।[०-९]+\s*॥)[ \t]*\*\*[ \t]*$"
  )
  matches = list(emb_re.finditer(text))
  if not matches:
    return [("HEAD_HARADATTA", "", text.strip())]
  out: list[tuple[str, str, str]] = []
  head = text[: matches[0].start()].strip()
  if head:
    out.append(("HEAD_HARADATTA", "", head))
  for idx, m in enumerate(matches):
    sutra = regex.sub(r"\n[ \t>]+", "  \n", m.group(1).strip())
    end = matches[idx + 1].start() if idx + 1 < len(matches) else len(text)
    comm = text[m.end() : end].strip()
    out.append(("CLUSTER", sutra, comm))
  return out


def _normalize_sutra_end_dandas(text: str) -> str:
  """Normalize malformed double-danda verse numbers like ``॥ १५ १० ॥`` or ``। २३।२८ ॥``."""
  return regex.sub(
    r"[।॥]\s*([०-९]+)[\s।.]+([०-९]+)\s*[।॥]\s*$",
    lambda m: f"॥ {m.group(1)}।{m.group(2)} ॥",
    (text or "").strip(),
  )


def _reattach_orphan_footnote_defs(block_body: str) -> str:
  """Attach a ``सूत्रपाठः[^id]`` marker inside a commentary block when a pre-existing definition has no ref."""
  prose, defs = _extract_defs_and_clean_prose(block_body)
  if not defs:
    return (block_body or "").strip()
  used = {r.strip() for r in regex.findall(footnote_helper.REF_PATTERN, prose)}
  unused = [fid for fid in defs if fid not in used]
  if not unused:
    return (block_body or "").strip()
  markers = " ".join(f"सूत्रपाठः[^{fid}] ।" for fid in unused)
  if prose and not prose.startswith((">", "#")):
    updated_prose = f"{markers} {prose}"
  else:
    updated_prose = f"{markers}\n\n{prose}".strip() if prose else markers
  combined = updated_prose + "\n\n" + "\n\n".join(defs.values())
  return footnote_helper.define_footnotes_near_use(combined, preserve_ids=True).strip()


def _classify_gautama_gap(gap: str) -> tuple[list[str], list[tuple[str, str]]]:
  """Partition a non-structural gap string into ``(structural_lines, [(kind, text)])``."""
  if not gap.strip():
    return [], []
  # Split on blank-separated paragraphs, keeping quote continuity (`> ...`) if followed by same para?
  # Keep consecutive lines unless separated by `\n\n`, EXCEPT keep embedded **SUTRA** with its following paras.
  emb_split = _split_embedded_sutras_in_text(gap)
  if len(emb_split) > 1 or (len(emb_split) == 1 and emb_split[0][0] == "CLUSTER"):
    items: list[tuple[str, str]] = []
    for kind, sutra, comm in emb_split:
      if kind == "HEAD_HARADATTA":
        items.append(("HARADATTA", comm))
      else:
        items.append(("NEW_CLUSTER_SUTRA", sutra))
        if comm:
          items.append(("NEW_CLUSTER_HARADATTA", comm))
    return [], items

  # No embedded **SUTRA** markers: partition paragraphs into structural headers, preceding हरदत्तः, or next प्रस्तावः
  paras = [p.strip() for p in regex.split(r"\n\s*\n", gap.strip()) if p.strip()]
  structural: list[str] = []
  prose_paras: list[str] = []
  for p in paras:
    if _is_gautama_structural_line(p):
      structural.append(p)
    else:
      prose_paras.append(p)

  if not prose_paras:
    return structural, []

  # Group consecutive paragraphs ending at `॥ <ch>।<n> ॥` as HARADATTA (commentary on preceding sutra),
  # and remaining trailing short paragraph(s) without `॥ ch।n ॥` as NEXT_PRASTAVA (intro to next sutra).
  items = []
  last_hara_idx = -1
  for i, p in enumerate(prose_paras):
    if regex.search(r"॥\s*[०-९]+।\s*[०-९]+\s*॥\s*$", p) or regex.search(r"इति\s*॥\s*[०-९]+", p):
      last_hara_idx = i
  if last_hara_idx >= 0:
    hara_text = "\n\n".join(prose_paras[: last_hara_idx + 1])
    items.append(("HARADATTA", hara_text))
    if last_hara_idx + 1 < len(prose_paras):
      items.append(("NEXT_PRASTAVA", "\n\n".join(prose_paras[last_hara_idx + 1 :])))
  else:
    items.append(("NEXT_PRASTAVA", "\n\n".join(prose_paras)))
  return structural, items


def _unwrap_all_details_if_wrapped(body: str) -> str:
  """Flatten pre-existing ``सर्वाष् टीकाः`` / ``सर्वा अवतारिकाः`` wrappers for idempotent re-runs."""
  blocks = details_common.parse_top_level_details(body)
  if not any(t.strip() in ("सर्वाष् टीकाः", "सर्वा अवतारिकाः") for _, _, t, _ in blocks):
    return body
  out: list[str] = []
  pos = 0
  for s, e, t, b in blocks:
    out.append(body[pos:s])
    if t.strip() in ("सर्वाष् टीकाः", "सर्वा अवतारिकाः"):
      out.append(b.strip())
    else:
      out.append(body[s:e])
    pos = e
  out.append(body[pos:])
  return "".join(out)


def repair_gautama_chapter(md_text: str, *, chapter_num: int) -> str:
  """Repair unwrapped Haradatta prose, embedded sūtras, and chapter lead-ins in Gautama ``sarva-prastutiH``."""
  fm, body = strip_frontmatter(md_text)
  body = _unwrap_all_details_if_wrapped(body)
  spans = details_common.parse_top_level_details(body)
  if not spans:
    return md_text

  # Parse into structured list of nodes we can inspect and splice cleanly
  nodes: list[dict] = []
  pos = 0
  for b_idx, (s, e, title, blk_body) in enumerate(spans):
    gap = body[pos:s]
    gap_lines = [l.strip() for l in gap.splitlines() if l.strip()]
    structural_only = "\n\n".join(l for l in gap_lines if _is_gautama_structural_line(l))
    non_struct = "\n\n".join(p for p in regex.split(r"\n\s*\n", gap.strip()) if p.strip() and not _is_gautama_structural_line(p.strip()))

    if b_idx == 0 and non_struct:
      # Keep leading chapter heading outside, wrap leading prose/mangala in हरदत्त-प्रस्तावः
      if structural_only:
        nodes.append({"kind": "RAW", "text": structural_only})
      nodes.append({"kind": "DETAIL", "title": "हरदत्त-प्रस्तावः", "body": non_struct, "open": False})
    else:
      if structural_only:
        nodes.append({"kind": "RAW", "text": structural_only})
      if non_struct:
        _, g_items = _classify_gautama_gap(non_struct)
        for gk, gv in g_items:
          if gk == "HARADATTA":
            # Belongs to the preceding cluster before its मस्करी block!
            insert_at = len(nodes)
            while insert_at > 0 and nodes[insert_at - 1].get("title") in ("मस्करी", "हरदत्त-प्रस्तावः"):
              insert_at -= 1
            nodes.insert(insert_at, {"kind": "DETAIL", "title": "हरदत्तः", "body": gv, "open": False})
          elif gk == "NEXT_PRASTAVA":
            nodes.append({"kind": "DETAIL", "title": "हरदत्त-प्रस्तावः", "body": gv, "open": False})
          elif gk == "NEW_CLUSTER_SUTRA":
            norm_sutra = _normalize_sutra_end_dandas(gv)
            nodes.append({"kind": "DETAIL", "title": "विश्वास-प्रस्तुतिः", "body": norm_sutra, "open": True})
            nodes.append({"kind": "DETAIL", "title": "मूलम्", "body": norm_sutra, "open": False})
          elif gk == "NEW_CLUSTER_HARADATTA":
            nodes.append({"kind": "DETAIL", "title": "हरदत्तः", "body": gv, "open": False})

    # Inspect current block (check for embedded sūtras inside हरदत्तः)
    st = title.strip()
    if st == "हरदत्तः":
      split_items = _split_embedded_sutras_in_text(blk_body)
      if len(split_items) > 1 or (len(split_items) == 1 and split_items[0][0] == "CLUSTER"):
        for sk, sutra, comm in split_items:
          if sk == "HEAD_HARADATTA" and comm:
            nodes.append({"kind": "DETAIL", "title": "हरदत्तः", "body": comm, "open": False})
          elif sk == "CLUSTER":
            norm_sutra = _normalize_sutra_end_dandas(sutra)
            nodes.append({"kind": "DETAIL", "title": "विश्वास-प्रस्तुतिः", "body": norm_sutra, "open": True})
            nodes.append({"kind": "DETAIL", "title": "मूलम्", "body": norm_sutra, "open": False})
            if comm:
              nodes.append({"kind": "DETAIL", "title": "हरदत्तः", "body": comm, "open": False})
        pos = e
        continue

    cleaned_body = blk_body.strip()
    if st.startswith("विश्वास-प्रस्तुतिः") or st == "मूलम्":
      cleaned_body = _normalize_sutra_end_dandas(cleaned_body)
    elif st == "मस्करी":
      cleaned_body = _reattach_orphan_footnote_defs(cleaned_body)

    is_open = bool(regex.match(r"^<details\s+open\b", body[s:e]))
    nodes.append({"kind": "DETAIL", "title": st, "body": cleaned_body, "open": is_open})
    pos = e

  tail = body[pos:].strip()
  if tail:
    tail_lines = [l.strip() for l in tail.splitlines() if l.strip()]
    tail_struct = "\n\n".join(l for l in tail_lines if _is_gautama_structural_line(l))
    tail_non_struct = "\n\n".join(
      p
      for p in regex.split(r"\n\s*\n", tail)
      if p.strip() and not _is_gautama_structural_line(p.strip())
    )
    if tail_non_struct:
      _, t_items = _classify_gautama_gap(tail_non_struct)
      for gk, gv in t_items:
        if gk == "HARADATTA":
          insert_at = len(nodes)
          while insert_at > 0 and nodes[insert_at - 1].get("title") in ("मस्करी", "हरदत्त-प्रस्तावः"):
            insert_at -= 1
          nodes.insert(insert_at, {"kind": "DETAIL", "title": "हरदत्तः", "body": gv, "open": False})
        elif gk == "NEW_CLUSTER_SUTRA":
          nodes.append({"kind": "DETAIL", "title": "विश्वास-प्रस्तुतिः", "body": gv, "open": True})
          nodes.append({"kind": "DETAIL", "title": "मूलम्", "body": gv, "open": False})
        elif gk == "NEW_CLUSTER_HARADATTA":
          nodes.append({"kind": "DETAIL", "title": "हरदत्तः", "body": gv, "open": False})
        elif gk == "NEXT_PRASTAVA":
          nodes.append({"kind": "RAW", "text": gv})
    if tail_struct:
      nodes.append({"kind": "RAW", "text": tail_struct})

  out_chunks: list[str] = []
  for nd in nodes:
    if nd["kind"] == "RAW":
      out_chunks.append(nd["text"])
    else:
      attr = " open" if nd["open"] else ""
      out_chunks.append(f"<details{attr}><summary>{nd['title']}</summary>\n\n{nd['body']}\n</details>")

  res_body = "\n\n".join(out_chunks) + "\n"
  return (fm.rstrip() + "\n\n" + res_body) if fm else res_body


def _norm_skt_for_maskari(s: str) -> str:
  cleaned = regex.sub(r"[\s।॥०-९\d\[\]\^\*_>`~\"“”‘’,.;:?!()—–-]+|</?[^>]+>", "", s or "")
  return cleaned


def _norm_skt_sutra_match(s: str) -> str:
  s = regex.sub(r"॥[^॥]*॥|\[\^[^\]]+\]|\[[^\]]+\]", "", s or "")
  s = _clean_sanskrit_surface(s)
  return regex.sub(r"\s+", "", s)


def rescue_missing_maskari(
  chapter_texts: dict[str, str],
  maskari_md_text: str,
) -> tuple[dict[str, str], str, dict]:
  """Preserve Maskarin attribution, upodghāta, missing commentary blocks, and footnotes into Gautama chapters.

  Returns ``(updated_chapters, attribution_details_html, stats_dict)``.
  """
  m_attr = regex.search(
    r"<details[^>]*><summary>विस्तारः[^<]*</summary>.*?</details>",
    maskari_md_text,
    flags=regex.DOTALL,
  )
  attr_html = ""
  if m_attr:
    attr_inner = regex.search(r"</summary>(.*?)</details>", m_attr.group(0), flags=regex.DOTALL)
    inner = attr_inner.group(1).strip() if attr_inner else ""
    attr_html = f"<details><summary>मस्करी - विस्तारः (द्रष्टुं नोद्यम्)</summary>\n\n{inner}\n</details>"

  # Extract global Maskari footnote definitions keyed by raw id (e.g. `१`..`७८`)
  mask_body = maskari_md_text[m_attr.end() :] if m_attr else maskari_md_text
  all_mask_defs: dict[str, str] = {}
  for m in regex.finditer(footnote_helper.DEFINITION_PATTERN, mask_body):
    all_mask_defs[m.group("id").strip()] = m.group(0).strip()

  # Extract opening upodghāta before **वेदो धर्ममूलम् ॥ १.१ ॥**
  first_sutra_m = regex.search(r"(?m)^\*\*वेदो धर्ममूलम्", mask_body)
  upodghata = mask_body[: first_sutra_m.start()].strip() if first_sutra_m else ""
  if upodghata:
    # Retain only defs used inside upodghāta and place near use
    up_prose, _ = _extract_defs_and_clean_prose(upodghata)
    up_refs = list(dict.fromkeys(r.strip() for r in regex.findall(footnote_helper.REF_PATTERN, up_prose)))
    up_defs = [all_mask_defs[r] for r in up_refs if r in all_mask_defs]
    if up_defs:
      upodghata = footnote_helper.define_footnotes_near_use(
        up_prose + "\n\n" + "\n\n".join(up_defs),
        preserve_ids=True,
      ).strip()
    else:
      upodghata = up_prose

  mask_rest = mask_body[first_sutra_m.start() :] if first_sutra_m else mask_body

  # Split mask_rest into 28 chapters by **इति ... गौतमभाष्ये ...** OR chapter headers
  # Note: some chapters end with **इति ...**, Ch 1 ends at **अथ द्वितीयो ऽध्यायः**, etc.
  ch_hdr_re = regex.compile(
    r"(?m)^\*\*(?:अथ\s+(?:प्रथम|द्वितीय|तृतीय|चतुर्थ|पञ्चम|षष्ठ|सप्तम|अष्टम|नवम|दशम|एकादश|द्वादश|त्रयोदश|चतुर्दश|पञ्चदश|षोडश|सप्तदश|अष्टादश|एकोनविंश|विंश|एकविंश|द्वाविंश|त्रयोविंश|चतुर्विंश|पञ्चविंश|षड्विंश|सप्तविंश|अष्टाविंश)[^\n]*|प्रथम|द्वितीय|तृतीय|चतुर्थ|पञ्चम|षष्ठ|सप्तम|अष्टम|नवम|दशम|एकादश|द्वादश|त्रयोदश|चतुर्दश|पञ्चदश|षोडश|सप्तदश|अष्टादश|एकोनविंश|विंश|एकविंश|द्वाविंश|त्रयोविंश|चतुर्विंश|पञ्चविंश|षड्विंश|सप्तविंश|अष्टाविंश)[^*]*ऽध्यायः[^*]*\*\*$"
  )
  # More reliably: match every bold sutra line **... ॥ <ch>.<num> ...** and group by <ch> (1..28)!
  sutra_hdr_re = regex.compile(
    r"(?m)^\*\*[ \t]*([^\n]*?)\s*॥\s*([०-९]+)\.([०-९]+)(?:[–-][०-९]+)?\s*॥\s*\*\*[ \t]*$"
  )
  # Clean chapter colophons from trailing commentary
  col_strip_re = regex.compile(r"(?m)^\*\*इति [^*]*गौतमभाष्ये[^*]*\*\*\s*$")
  ch_start_hdr_re = regex.compile(r"(?m)^\*\*[\p{Devanagari}\s\[\]]*?ऽध्यायः\s*\*\*\s*$")

  sutra_matches = list(sutra_hdr_re.finditer(mask_rest))
  mask_by_ch: dict[int, list[tuple[str, int, str]]] = {c: [] for c in range(1, 29)}
  mask_ch_intros: dict[int, str] = {}
  for idx, m in enumerate(sutra_matches):
    ch_n = int(m.group(2).translate(_ASCII_DIGITS))
    s_n = int(m.group(3).translate(_ASCII_DIGITS))
    start = m.end()
    end = sutra_matches[idx + 1].start() if idx + 1 < len(sutra_matches) else len(mask_rest)
    seg = mask_rest[start:end]
    # Check if segment ends with a chapter header + chapter-opening lead-in before next chapter's sutra 1
    ch_end_m = col_strip_re.search(seg)
    if ch_end_m:
      after_col = seg[ch_end_m.end() :]
      seg = seg[: ch_end_m.start()]
      # Strip chapter title header line like **तृतीयो ऽध्यायः** and capture italic intro lines before next chapter
      after_clean = ch_start_hdr_re.sub("", after_col).strip()
      if after_clean and ch_n + 1 <= 28:
        mask_ch_intros[ch_n + 1] = after_clean
    seg = ch_start_hdr_re.sub("", seg)
    seg_prose, _ = _extract_defs_and_clean_prose(seg)
    mask_by_ch.setdefault(ch_n, []).append((m.group(1).strip(), s_n, seg_prose.strip()))

  # Global normalized stream of all existing मस्करी text across all updated chapters
  existing_mask_all = "\n".join(
    b
    for ch_text in chapter_texts.values()
    for _, _, t, b in details_common.parse_top_level_details(ch_text)
    if "मस्करी" in t
  )
  existing_norm = _norm_skt_for_maskari(existing_mask_all)

  updated = dict(chapter_texts)
  # Inject upodghata in 01.md and any chapter-opening Maskari intro in subsequent chapters
  if upodghata and "01" in updated and "<summary>मस्करी - प्रस्तावः</summary>" not in updated["01"]:
    updated["01"] = commentary_helper.upsert_detail_before_anchor(
      updated["01"],
      "मस्करी - प्रस्तावः",
      upodghata,
      anchor_title="विश्वास-प्रस्तुतिः",
      fallback_position="start",
    )
  for intro_ch, intro_txt in mask_ch_intros.items():
    key_i = f"{intro_ch:02d}"
    if key_i in updated and _norm_skt_for_maskari(intro_txt) not in existing_norm and "<summary>मस्करी - प्रस्तावः</summary>" not in updated[key_i]:
      updated[key_i] = commentary_helper.upsert_detail_before_anchor(
        updated[key_i],
        "मस्करी - प्रस्तावः",
        intro_txt,
        anchor_title="विश्वास-प्रस्तुतिः",
        fallback_position="start",
      )

  inserted_new_blocks = 0
  appended_split_blocks = 0
  footnotes_rebound = 0

  for ch_n in range(1, 29):
    ch_key = f"{ch_n:02d}"
    md_text = updated[ch_key]
    fm, body = strip_frontmatter(md_text)
    spans = details_common.parse_top_level_details(body)
    # Build ordered list of clusters in chapter: each starts at विश्वास-प्रस्तुतिः
    clusters: list[dict] = []
    for si, (s, e, t, b) in enumerate(spans):
      st = t.strip()
      if st == "विश्वास-प्रस्तुतिः":
        clusters.append({"vp_idx": si, "mulam_idx": None, "hara_idx": None, "mask_idx": None, "skt": b.strip()})
      elif clusters:
        if st == "मूलम्" and clusters[-1]["mulam_idx"] is None:
          clusters[-1]["mulam_idx"] = si
        elif st == "हरदत्तः" and clusters[-1]["hara_idx"] is None:
          clusters[-1]["hara_idx"] = si
        elif st == "मस्करी" and clusters[-1]["mask_idx"] is None:
          clusters[-1]["mask_idx"] = si

    ch_mask_items = mask_by_ch.get(ch_n, [])
    # Find items not yet covered in existing_norm (or missing from this chapter)
    ch_mask_norm = _norm_skt_for_maskari(
      "\n".join(spans[c["mask_idx"]][3] for c in clusters if c["mask_idx"] is not None)
    )
    missing_items: list[tuple[int, str, int, str]] = []
    for mi, (m_sutra, m_s_num, m_prose) in enumerate(ch_mask_items):
      # Filter pure footnotes / short boilerplate transitions
      pn = _norm_skt_for_maskari(m_prose)
      if len(pn) < 8:
        continue
      probe = pn[: min(28, len(pn))]
      if probe not in ch_mask_norm and probe not in existing_norm:
        missing_items.append((mi, m_sutra, m_s_num, m_prose))

    # Attach any missing items to the best matching cluster in monotonically valid position
    # Also ensure every existing मस्करी block in this chapter has all its referenced [^..] defs present!
    cluster_norms = [_norm_skt_sutra_match(c["skt"]) for c in clusters]
    # Track edits per span index or after span index
    append_to_span: dict[int, list[str]] = {}
    insert_new_mask_after_span: dict[int, list[str]] = {}

    def _with_local_defs(prose_txt: str, existing_block_txt: str = "") -> str:
      _, existing_defs = _extract_defs_and_clean_prose(existing_block_txt)
      refs = list(dict.fromkeys(r.strip() for r in regex.findall(footnote_helper.REF_PATTERN, prose_txt + "\n" + existing_block_txt)))
      needed = [all_mask_defs[r] for r in refs if r in all_mask_defs and r not in existing_defs]
      nonlocal footnotes_rebound
      footnotes_rebound += len(needed)
      if not needed:
        return prose_txt
      return footnote_helper.define_footnotes_near_use(
        prose_txt + "\n\n" + "\n\n".join(needed),
        preserve_ids=True,
      ).strip()

    for _, m_sutra, m_s_num, m_prose in missing_items:
      mn = _norm_skt_sutra_match(m_sutra)
      # Find cluster with best stem overlap (prefer monotonic / closest relative index)
      best_ci = 0
      best_sc = -1e9
      for ci, cn in enumerate(cluster_norms):
        # 3-char shingle overlap
        if len(mn) >= 3 and len(cn) >= 3:
          sh_m = {mn[k : k + 3] for k in range(len(mn) - 2)}
          sh_c = {cn[k : k + 3] for k in range(len(cn) - 2)}
          inter = len(sh_m & sh_c)
          jacc = inter / max(1, len(sh_m | sh_c))
        else:
          jacc = 1.0 if mn and mn == cn else 0.0
        pos_pen = 0.35 * abs(ci / max(1, len(clusters)) - (m_s_num - 1) / max(1, len(ch_mask_items)))
        sc = 5.0 * jacc + (2.0 if mn and (mn in cn or cn in mn) else 0.0) - pos_pen
        if sc > best_sc:
          best_sc = sc
          best_ci = ci
      target_c = clusters[best_ci]
      hdr_prefix = f"{m_sutra} " if m_sutra else ""
      formatted_part = f"**{hdr_prefix}॥ {to_dev_digits(ch_n)}.{to_dev_digits(m_s_num)} ॥**\n\n{m_prose}"
      if target_c["mask_idx"] is not None:
        appended_split_blocks += 1
        si = target_c["mask_idx"]
        append_to_span.setdefault(si, []).append(formatted_part)
      else:
        inserted_new_blocks += 1
        anchor_si = target_c["hara_idx"] if target_c["hara_idx"] is not None else (target_c["mulam_idx"] if target_c["mulam_idx"] is not None else target_c["vp_idx"])
        insert_new_mask_after_span.setdefault(anchor_si, []).append(m_prose)

    # Rebuild body splicing additions & resolving missing footnote defs on all मस्करी blocks
    parts: list[str] = []
    pos = 0
    for si, (s, e, t, b) in enumerate(spans):
      parts.append(body[pos:s])
      st = t.strip()
      block_str = body[s:e]
      if st == "मस्करी":
        extras = append_to_span.get(si, [])
        new_body_raw = b.strip() + ("\n\n" + "\n\n".join(extras) if extras else "")
        _, cur_defs = _extract_defs_and_clean_prose(new_body_raw)
        refs = list(dict.fromkeys(r.strip() for r in regex.findall(footnote_helper.REF_PATTERN, new_body_raw)))
        missing_defs = [all_mask_defs[r] for r in refs if r in all_mask_defs and r not in cur_defs]
        if extras or missing_defs:
          footnotes_rebound += len(missing_defs)
          full_txt = new_body_raw + ("\n\n" + "\n\n".join(missing_defs) if missing_defs else "")
          full_txt = footnote_helper.define_footnotes_near_use(full_txt, preserve_ids=True).strip()
          block_str = f"<details><summary>मस्करी</summary>\n\n{full_txt}\n</details>"
      parts.append(block_str)
      if si in insert_new_mask_after_span:
        joined_new = "\n\n".join(insert_new_mask_after_span[si])
        joined_new = _with_local_defs(joined_new)
        parts.append(f"\n\n<details><summary>मस्करी</summary>\n\n{joined_new}\n</details>")
      pos = e
    parts.append(body[pos:])
    new_body = "".join(parts)
    updated[ch_key] = (fm.rstrip() + "\n\n" + new_body.lstrip()) if fm else new_body

  stats = {
    "inserted_new_blocks": inserted_new_blocks,
    "appended_split_blocks": appended_split_blocks,
    "footnotes_rebound": footnotes_rebound,
  }
  return updated, attr_html, stats


def integrate_buhler_into_gautama_chapter(
  md_text: str,
  buhler_units: list[BuhlerUnit],
  *,
  chapter_num: int,
) -> tuple[str, list[AlignedStep]]:
  """Repair structure, insert Bühler blocks above ``मूलम्``, add VERSE_ID suffixes, and wrap wrappers."""
  repaired = repair_gautama_chapter(md_text, chapter_num=chapter_num)
  fm, body = strip_frontmatter(repaired)
  spans = details_common.parse_top_level_details(body)
  clusters: list[SanskritCluster] = []
  cluster_mulam_span_idx: list[int] = []

  for si, (_, _, t, b) in enumerate(spans):
    st = t.strip()
    if st == "विश्वास-प्रस्तुतिः":
      num_m = regex.search(r"॥\s*[०-९]+[।\.]([०-९]+)", b)
      s_num = int(num_m.group(1).translate(_ASCII_DIGITS)) if num_m else None
      # Collect immediately preceding हरदत्त-प्रस्तावः if any
      prev_hint = ""
      if si > 0 and spans[si - 1][2].strip() == "हरदत्त-प्रस्तावः":
        prev_hint = spans[si - 1][3].strip()
      clusters.append(
        SanskritCluster(
          idx=len(clusters),
          sutra_num=s_num,
          sanskrit_text=b.strip(),
          hint_text=prev_hint,
        )
      )
      cluster_mulam_span_idx.append(si)
    elif st == "मूलम्" and clusters and len(cluster_mulam_span_idx) == len(clusters):
      cluster_mulam_span_idx[-1] = si
    elif st == "हरदत्तः" and clusters:
      c_prev = clusters[-1]
      clusters[-1] = SanskritCluster(
        idx=c_prev.idx,
        sutra_num=c_prev.sutra_num,
        sanskrit_text=c_prev.sanskrit_text,
        hint_text=(c_prev.hint_text + "\n" + b.strip()).strip(),
      )

  # Track cluster anchor span index (`मूलम्` span index for each cluster)
  steps = align_buhler_to_clusters(clusters, buhler_units, trust_sutra_numbers=False)

  insert_before_span: dict[int, list[str]] = {}
  insert_after_span: dict[int, list[str]] = {}
  last_cluster_end_span = -1

  # Determine trailing span of each cluster (last of VP, मूलम्, हरदत्तः, मस्करी before next cluster's प्रस्तावः/VP)
  cluster_last_span: dict[int, int] = {}
  cur_ci = -1
  for si, (_, _, t, _) in enumerate(spans):
    st = t.strip()
    if st == "विश्वास-प्रस्तुतिः":
      cur_ci += 1
      cluster_last_span[cur_ci] = si
    elif cur_ci >= 0 and st in ("मूलम्", "हरदत्तः", "मस्करी"):
      cluster_last_span[cur_ci] = si

  for step in steps:
    if not step.cluster_indices:
      # Bühler-only sūtra(s): emit a self-contained सर्वाष् टीकाः wrapper at this position
      joined = "\n\n".join(step.buhler_bodies)
      tikah_buhler = (
        "<details><summary>सर्वाष् टीकाः</summary>\n\n"
        f"<details><summary>Bühler</summary>\n\n{joined}\n</details>\n"
        "</details>"
      )
      if last_cluster_end_span >= 0:
        insert_after_span.setdefault(last_cluster_end_span, []).append(tikah_buhler)
      else:
        insert_before_span.setdefault(0, []).append(tikah_buhler)
      continue
    for ci, b_body in zip(step.cluster_indices, step.buhler_bodies):
      anchor_si = cluster_mulam_span_idx[ci]
      insert_before_span.setdefault(anchor_si, []).append(
        f"<details><summary>Bühler</summary>\n\n{b_body}\n</details>"
      )
      last_cluster_end_span = cluster_last_span[ci]
    if not step.buhler_bodies:
      for ci in step.cluster_indices:
        last_cluster_end_span = cluster_last_span[ci]

  parts: list[str] = []
  pos = 0
  for si, (s, e, _, _) in enumerate(spans):
    parts.append(body[pos:s])
    if si in insert_before_span:
      parts.append("\n\n".join(insert_before_span[si]) + "\n\n")
    parts.append(body[s:e])
    if si in insert_after_span:
      parts.append("\n\n" + "\n\n".join(insert_after_span[si]))
    pos = e
  parts.append(body[pos:])

  rebuilt = (fm.rstrip() + "\n\n" + "".join(parts).lstrip()) if fm else "".join(parts)
  rebuilt = commentary_helper.add_verse_ids_to_prastuti(rebuilt, strip_svaras=False)
  rebuilt = commentary_helper.wrap_vedic_details(rebuilt)
  return rebuilt, steps


_VISNU_OCR_NEXT_NUM = {
  (61, 9): 10,
  (67, 16): 36,
  (71, 224): 24,
  (82, 29): 30,
  (90, 116): 16,
  (96, 89): 90,
}


def _loc_trailing_int(loc: str, fallback: int) -> int:
  tail = loc.rsplit(".", 1)[-1]
  m = regex.search(r"^(\d+)", tail)
  return int(m.group(1)) if m else fallback


def _distribute_notes_to_chunks(
  chunks: list[tuple[int, str, str]],
  notes_map: dict[str, str],
) -> list[tuple[int, str, str, tuple[tuple[str, str], ...]]]:
  """Assign footnotes to split prose chunks matching inline refs or leading note numbers."""
  if not notes_map:
    return [(num, loc, txt, ()) for num, loc, txt in chunks]

  chunk_refs: list[set[str]] = []
  for _, _, txt in chunks:
    chunk_refs.append({f"[^{m}]" for m in regex.findall(r"\^([A-Za-z0-9_]+)", txt)})

  # When notes sit all together at the tail of the last chunk, map leading 'N.' / 'N,' prefixes if present
  all_tail_ids = [
    nid
    for nid in notes_map
    if all(nid not in refs for refs in chunk_refs[:-1]) and nid in chunk_refs[-1]
  ]
  if len(chunks) > 1 and len(all_tail_ids) == len(chunk_refs[-1]) and len(chunk_refs[-1]) >= 1:
    moved: list[tuple[int, str, str, list[str]]] = [
      (num, loc, txt, []) for num, loc, txt in chunks
    ]
    last_refs_txt = chunks[-1][2]
    for nid in all_tail_ids:
      nbody = notes_map[nid]
      m_num = regex.match(r"^\s*(\d+)[.,\-\s]", nbody)
      target_ci = 0
      if m_num:
        target_num = int(m_num.group(1))
        for ci, (c_num, _, _, _) in enumerate(moved):
          if c_num == target_num:
            target_ci = ci
            break
      if target_ci != len(chunks) - 1:
        last_refs_txt = regex.sub(rf"\s*{regex.escape(nid)}", "", last_refs_txt).strip()
        moved[target_ci] = (
          moved[target_ci][0],
          moved[target_ci][1],
          moved[target_ci][2] + f" {nid}",
          moved[target_ci][3] + [nid],
        )
      else:
        moved[target_ci][3].append(nid)
    moved[-1] = (moved[-1][0], moved[-1][1], last_refs_txt, moved[-1][3])
    out = []
    for num, loc, txt, ids in moved:
      inline_only = [f"[^{m}]" for m in regex.findall(r"\^([A-Za-z0-9_]+)", txt)]
      used = tuple((k, notes_map[k]) for k in dict.fromkeys(inline_only + ids) if k in notes_map)
      out.append((num, loc, txt.strip(), used))
    return out

  out = []
  for (num, loc, txt), refs in zip(chunks, chunk_refs):
    used = tuple((nid, body) for nid, body in notes_map.items() if nid in refs)
    out.append((num, loc, txt, used))
  return out


def jolly_passages_to_buhler_units(
  passages: list[Any],
  *,
  split_inline_sacred_texts: bool = False,
  split_dual_group_numbers: bool = False,
  strip_leading_num_glitch: bool = False,
) -> list[BuhlerUnit]:
  """Convert ``indike.IndikePassage`` items into ``BuhlerUnit`` instances with near-use notes.

  Handles Sacred-Texts `.p1/.p2` mid-sentence continuations (like Viṣṇu 64.5.p1+p2),
  embedded `N,` / `N.` / `N-` sub-passages, OCR number slips, `[sic]` tags,
  grouped verses (like Bṛhaspati ``7, 8.`` / ``65, 66.``), and leading OCR glitches.
  """
  raw_entries: list[tuple[int, str, str, dict[str, str]]] = []
  for idx, p in enumerate(passages, 1):
    prose = p.prose.strip()
    if split_inline_sacred_texts:
      prose = regex.sub(r"\s*\[sic\]", "", prose).strip()
      prose = regex.sub(r"(?<=[.;])\s+(\d{1,3})-\s+(?=[A-Z])", r" \1. ", prose)
    notes_map: dict[str, str] = {}
    for raw_k, raw_v in getattr(p, "notes", ()) or ():
      nid = raw_k if raw_k.startswith("[^") else f"[^{raw_k}]"
      notes_map[nid] = raw_v
    num = _loc_trailing_int(p.loc, idx)
    if (
      split_inline_sacred_texts
      and raw_entries
      and (num < raw_entries[-1][0] or p.loc == raw_entries[-1][1])
      and p.loc.split(".", 1)[0] == raw_entries[-1][1].split(".", 1)[0]
      and regex.search(r",\s*$", raw_entries[-1][2])
      and not regex.match(r"^(?:\[)?(?:\d{1,3}|S)[.,]\s", prose)
    ):
      prev_num, prev_loc, prev_prose, prev_notes = raw_entries[-1]
      # Fix Sacred-Texts OCR slip where 18 was mis-numbered 19 right before .p2's real 19.
      if (
        prev_num == 19
        and len(raw_entries) >= 2
        and raw_entries[-2][0] == 17
        and regex.search(r"(?<=[.;][)'\"]?)\s+19\.\s", prose)
      ):
        prev_num = 18
        prev_loc = f"{prev_loc.rsplit('.', 1)[0]}.18" if "." in prev_loc else "18"
      prev_notes.update(notes_map)
      raw_entries[-1] = (prev_num, prev_loc, f"{prev_prose} {prose}".strip(), prev_notes)
      continue
    if split_inline_sacred_texts:
      # Fix Sacred-Texts OCR 'S.' for '8.' (Viṣṇu 20.8, 79.8) when following 7
      if num == 7 or (raw_entries and raw_entries[-1][0] == 7) or "7." in prose:
        prose = regex.sub(r"(?<=[.;][)'\"]?)\s+S\.\s+(?=[A-Z])", " 8. ", prose)
    raw_entries.append((num, p.loc, prose, notes_map))

  split_re = (
    r"(?<=[.;][)'\"]?)\s+(\[?)(\d{1,3}(?:\s*,\s*\d{1,3})?)[.,]\s+(?=[A-Z('\[a-z])"
    if split_dual_group_numbers
    else r"(?<=[.;][)'\"]?)\s+()(\d{1,3})[.,]\s+(?=[A-Z('\[a-z])"
  )

  units: list[BuhlerUnit] = []
  for base_num, base_loc, prose, notes_map in raw_entries:
    if strip_leading_num_glitch:
      m_lead = regex.match(r"^(\d{1,2})\.\s+(?=[A-Z])", prose)
      if m_lead and base_num >= 100 and str(base_num).endswith(m_lead.group(1)):
        prose = prose[m_lead.end() :].strip()

    chunks: list[tuple[int, str, str]] = []
    if split_inline_sacred_texts or split_dual_group_numbers:
      cur_num = base_num
      cur_loc = base_loc
      last_pos = 0
      prefix_bracket = ""
      ch_prefix = base_loc.rsplit(".", 1)[0] if "." in base_loc else ""
      for m in regex.finditer(split_re, prose):
        cand_raw = m.group(2)
        first_cand = int(cand_raw.split(",")[0].strip())
        fixed_num = _VISNU_OCR_NEXT_NUM.get((cur_num, first_cand))
        if fixed_num is None:
          if first_cand == 19 and base_num == 5 and ".p" not in base_loc and cur_num <= 18:
            # 64.5.p1+p2 merged stream: .p1 holds 5..18 so first .p2 number is 19
            fixed_num = 19
          elif cur_num < first_cand <= cur_num + 5:
            fixed_num = first_cand
          elif split_dual_group_numbers and m.group(1) == "[" and cur_num < first_cand <= cur_num + 2:
            fixed_num = first_cand
          elif first_cand == cur_num:
            fixed_num = cur_num + 1
          elif cur_num >= 60 and (cur_num // 10) * 10 + (first_cand % 10) == cur_num + 1:
            fixed_num = cur_num + 1
        if fixed_num is None:
          continue
        head = (prefix_bracket + prose[last_pos : m.start()]).strip()
        if head:
          chunks.append((cur_num, cur_loc, head))
        cur_num = fixed_num
        cur_loc = f"{ch_prefix}.{fixed_num}" if ch_prefix else str(fixed_num)
        prefix_bracket = m.group(1) or ""
        last_pos = m.end()
      tail = (prefix_bracket + prose[last_pos:]).strip()
      if tail or not chunks:
        chunks.append((cur_num, cur_loc, tail))
    else:
      chunks = [(base_num, base_loc, prose)]

    for c_num, c_loc, c_txt, c_notes in _distribute_notes_to_chunks(chunks, notes_map):
      def_lines = [f"{nid}: {nbody}" for nid, nbody in c_notes]
      if def_lines:
        scoped_body = footnote_helper.define_footnotes_near_use(
          c_txt + "\n\n" + "\n\n".join(def_lines),
          preserve_ids=True,
        ).strip()
      else:
        scoped_body = c_txt
      units.append(
        BuhlerUnit(
          file_num=c_num,
          label=c_loc,
          scoped_body=scoped_body,
          plain_text=_plain_en_for_scoring(scoped_body),
        )
      )
  return units


_REORDERED_STOP_STEMS = _STOP_LEX_STEMS | frozenset({"पुन", "अप", "गच्छ"})
_REORDERED_GENERIC_STEMS = _REORDERED_STOP_STEMS | frozenset({
  "राज",
  "धर्म",
  "अर्थ",
  "दण्ड",
  "कर्म",
  "धन",
  "नर",
  "द्वि",
  "त्रि",
  "चतुर्थ",
  "पञ्च",
  "दश",
  "शत",
  "प्रथम",
})
_REORDERED_STOP_INDICES = frozenset(
  idx for idx, (skt, _) in enumerate(_LEX_ITEMS) if skt in _REORDERED_STOP_STEMS
)
_REORDERED_GENERIC_INDICES = frozenset(
  idx for idx, (skt, _) in enumerate(_LEX_ITEMS) if skt in _REORDERED_GENERIC_STEMS
)


def align_reordered_verses(
  clusters: list[SanskritCluster],
  buhlers: list[BuhlerUnit],
  *,
  min_score: float = 2.8,
  pos_weight: float = 0.35,
  emit_unmatched: bool = False,
) -> list[AlignedStep]:
  """Optimal partial 1:1 bipartite alignment via ``linear_sum_assignment`` for reordered digests.

  Used for reconstructed corpora such as Bṛhaspati where English verses appear in a different
  order from the Sanskrit critical edition and many Sanskrit verses have no translation.
  """
  if not clusters:
    if not buhlers or not emit_unmatched:
      return []
    return [AlignedStep((), (b.scoped_body,), (b.label,)) for b in buhlers]
  if not buhlers:
    return [AlignedStep((c.idx,), (), ()) for c in clusters]

  m = len(clusters)
  n = len(buhlers)
  c_feats = [_precompute_cluster_feats(c) for c in clusters]
  b_feats = [_precompute_buhler_feats(b) for b in buhlers]

  cost = [[1e6] * (n + m) for _ in range(m)]
  for i in range(m):
    for j in range(n):
      shared_lex = c_feats[i].core_lex & b_feats[j].prose_lex
      non_stop_hits = len(shared_lex - _REORDERED_STOP_INDICES)
      specific_hits = len(shared_lex - _REORDERED_GENERIC_INDICES) + sum(
        1 for s in b_feats[j].prose_stems4 if s in c_feats[i].core_slp
      )
      if specific_hits == 0 and non_stop_hits < 3:
        continue
      base_sc = _score_feats_pair(
        c_feats[i],
        (b_feats[j],),
        rel_pos_skt=0.0,
        rel_pos_en=0.0,
        trust_sutra_numbers=False,
      )
      # Remove stop-word connective bonus so 'not'/'or'/'if' never carry an unrelated pair
      base_sc -= 2.4 * len(shared_lex & _REORDERED_STOP_INDICES)
      sim = base_sc + pos_weight * (1.0 - abs(i / max(1, m) - j / max(1, n)))
      cost[i][j] = -sim
    cost[i][n + i] = -min_score

  row_ind, col_ind = linear_sum_assignment(cost)
  assign: dict[int, int] = {}
  used_b: set[int] = set()
  for r, c in zip(row_ind, col_ind):
    if c < n and -cost[r][c] >= min_score:
      assign[r] = c
      used_b.add(c)

  steps: list[AlignedStep] = []
  for i in range(m):
    if i in assign:
      b = buhlers[assign[i]]
      steps.append(AlignedStep((i,), (b.scoped_body,), (b.label,)))
    else:
      steps.append(AlignedStep((i,), (), ()))
  if emit_unmatched:
    for j, b in enumerate(buhlers):
      if j not in used_b:
        steps.append(AlignedStep((), (b.scoped_body,), (b.label,)))
  return steps


def split_bare_sanskrit_units(body: str) -> list[tuple[int | None, str]]:
  """Split bare Sanskrit sūtra/śloka body into ``(verse_num, text)`` pairs cleanly.

  Handles blank-separated units AND consecutive verses packed without blank lines between them.
  """
  units: list[tuple[int | None, str]] = []
  cur: list[str] = []
  end_num_re = regex.compile(r"॥\s*[०-९]+(?:[।\. ]+([०-९]+))?\s*॥\s*$")
  for raw_line in body.splitlines():
    s = raw_line.strip()
    if not s:
      if cur:
        joined = "  \n".join(cur)
        m = end_num_re.search(cur[-1])
        v_num = int(m.group(1).translate(_ASCII_DIGITS)) if (m and m.group(1)) else None
        units.append((v_num, joined))
        cur = []
      continue
    cur.append(s)
    m = end_num_re.search(s)
    if m and m.group(1):
      v_num = int(m.group(1).translate(_ASCII_DIGITS))
      units.append((v_num, "  \n".join(cur)))
      cur = []
  if cur:
    joined = "  \n".join(cur)
    m = end_num_re.search(cur[-1])
    v_num = int(m.group(1).translate(_ASCII_DIGITS)) if (m and m.group(1)) else None
    units.append((v_num, joined))
  return units


def parse_visnu_chapter(raw_text: str, *, chapter_num: int) -> dict[str, Any]:
  """Parse a bare Viṣṇu Smṛti chapter Markdown file into structured sūtra units."""
  fm, body = strip_frontmatter(raw_text)
  body = body.strip()
  # Drop garbled Sacred-Texts/MUM transcription marker like '[Eन्दोf ড়र्त्१]'
  body = regex.sub(r"\n?\[Eन्दोf[^\n]*\]\s*$", "", body).strip()
  # Normalize space-separated chapter/verse numbers like '॥ ६ ४१ ॥'
  body = regex.sub(r"॥\s*([०-९]+)\s+([०-९]+)\s*॥", r"॥ \1.\2 ॥", body)
  units = split_bare_sanskrit_units(body)
  return {
    "frontmatter": fm.strip(),
    "chapter": chapter_num,
    "units": [(num if num is not None else idx, txt) for idx, (num, txt) in enumerate(units, 1)],
    "trailing": "",
  }


def parse_narada_file(raw_text: str, *, default_chapter_num: int) -> dict[str, Any]:
  """Parse one bare Nārada Smṛti Markdown file preserving preambles, subheaders, and colophons."""
  fm, body = strip_frontmatter(raw_text)
  lines = body.strip().splitlines()
  preamble_lines: list[str] = []
  trailing_lines: list[str] = []
  seen_dev_english_m2 = False

  start_idx = 0
  while start_idx < len(lines):
    s = lines[start_idx].strip()
    if not s:
      start_idx += 1
      continue
    if s.startswith(("मातृका २ (", "[थे ", "इस् ", "इत्स् ")):
      seen_dev_english_m2 = True
      start_idx += 1
      continue
    if s.startswith("मातृका"):
      preamble_lines.append(s)
      start_idx += 1
      continue
    break
  if seen_dev_english_m2:
    preamble_lines.insert(
      0,
      "मातृका २\n\n"
      "> (Found only in MS P; this second Mātṛkā chapter included in Jolly's edition and "
      "translation is placed inline here rather than in an appendix.)",
    )

  end_idx = len(lines) - 1
  while end_idx >= start_idx:
    s = lines[end_idx].strip()
    if not s:
      end_idx -= 1
      continue
    if s in ("परिशिष्टम्", "नारदीयधर्मशास्त्रः समाप्तः।"):
      trailing_lines.insert(0, s)
      end_idx -= 1
      continue
    break

  mid_lines = lines[start_idx : end_idx + 1]
  items: list[dict[str, Any]] = []
  cur_lines: list[str] = []
  end_num_re = regex.compile(r"॥\s*([०-९]+)[।\.]([०-९]+)\s*॥\s*$")
  marker_only_re = regex.compile(r"^\[[^\]]+\]\s*$")

  def _flush_cur() -> None:
    nonlocal cur_lines
    if not cur_lines:
      return
    joined = "  \n".join(cur_lines)
    m = end_num_re.search(cur_lines[-1])
    ch_n = int(m.group(1).translate(_ASCII_DIGITS)) if m else default_chapter_num
    v_n = int(m.group(2).translate(_ASCII_DIGITS)) if m else None
    items.append({"kind": "verse", "chapter": ch_n, "verse": v_n, "text": joined})
    cur_lines = []

  for ln in mid_lines:
    s = ln.strip()
    if not s:
      _flush_cur()
      continue
    if marker_only_re.match(s) and not cur_lines:
      items.append({"kind": "heading", "text": s})
      continue
    cur_lines.append(s)
    if end_num_re.search(s):
      _flush_cur()
  _flush_cur()

  return {
    "frontmatter": fm.strip(),
    "preamble": "\n\n".join(preamble_lines).strip(),
    "items": items,
    "trailing": "\n\n".join(trailing_lines).strip(),
  }


def render_smrti_chapter(
  *,
  frontmatter: str,
  clusters: list[SanskritCluster],
  cluster_vids: list[str],
  buhler_units: list[BuhlerUnit],
  translator_title: str = "Jolly",
  trust_sutra_numbers: bool = True,
  preamble: str = "",
  trailing: str = "",
  avatarika_blocks: list[tuple[str, str]] | None = None,
  cluster_headings: dict[int, list[str]] | None = None,
  emit_buhler_only: bool = True,
  extra_tail_buhler_units: list[BuhlerUnit] | None = None,
) -> tuple[str, list[AlignedStep]]:
  """Render a Smṛti chapter Markdown file using aligned translation + मूलम् inside सर्वाष् टीकाः."""
  steps = align_buhler_to_clusters(
    clusters, buhler_units, trust_sutra_numbers=trust_sutra_numbers
  )
  parts: list[str] = [frontmatter.strip()]
  if preamble:
    parts.append(preamble.strip())
  if avatarika_blocks:
    inner_av = "\n\n".join(
      f"<details><summary>{t}</summary>\n\n{b.strip()}\n</details>"
      for t, b in avatarika_blocks
    )
    parts.append(f"<details><summary>सर्वा अवतारिकाः</summary>\n\n{inner_av}\n</details>")

  headings_map = cluster_headings or {}
  seen_clusters: set[int] = set()
  for step in steps:
    if not step.cluster_indices:
      if not emit_buhler_only:
        continue
      joined = "\n\n".join(step.buhler_bodies)
      tikah = (
        "<details><summary>सर्वाष् टीकाः</summary>\n\n"
        f"<details><summary>{translator_title}</summary>\n\n{joined}\n</details>\n"
        "</details>"
      )
      parts.append(tikah)
      continue

    for c_idx in step.cluster_indices:
      seen_clusters.add(c_idx)
      for hdr in headings_map.get(c_idx, []):
        parts.append(hdr)
      skt_text = clusters[c_idx].sanskrit_text
      vid = cluster_vids[c_idx]
      incipit = commentary_helper.extract_prastuti_incipit(skt_text, strip_svaras=False)
      vp_title = f"विश्वास-प्रस्तुतिः - {vid} {incipit}".strip()
      parts.append(f"<details open><summary>{vp_title}</summary>\n\n{skt_text}\n</details>")

      inner: list[str] = []
      if step.buhler_bodies:
        inner.append(
          f"<details><summary>{translator_title}</summary>\n\n{step.buhler_bodies[0]}\n</details>"
        )
      inner.append(f"<details><summary>मूलम्</summary>\n\n{skt_text}\n</details>")
      inner_joined = "\n\n".join(inner)
      parts.append(f"<details><summary>सर्वाष् टीकाः</summary>\n\n{inner_joined}\n</details>")

  assert len(seen_clusters) == len(clusters), "Missing Sanskrit clusters during rendering"
  if extra_tail_buhler_units and emit_buhler_only:
    joined_tail = "\n\n".join(u.scoped_body for u in extra_tail_buhler_units)
    parts.append(
      "<details><summary>सर्वाष् टीकाः</summary>\n\n"
      f"<details><summary>{translator_title}</summary>\n\n{joined_tail}\n</details>\n"
      "</details>"
    )
  if trailing:
    parts.append(trailing.strip())
  return "\n\n".join(parts) + "\n", steps


def _clean_brhaspati_raw_verse(txt: str) -> str:
  """Normalize lingering backslash line breaks and '#' pāda markers in unwrapped Bṛhaspati verses."""
  lines = []
  for ln in txt.strip().splitlines():
    s = regex.sub(r"\s*\\\s*$", "", ln).rstrip()
    s = regex.sub(r"\s*#\s*$", "", s)
    if "#" in s:
      s = regex.sub(r"\s*#\s*", "  \n", s)
    lines.append(s)
  return "  \n".join(lines).strip()


def _tokenize_brhaspati_chapter(md_text: str, *, chapter_num: int) -> tuple[str, list[dict[str, Any]]]:
  """Parse frontmatter + ordered verse/raw tokens from a Bṛhaspati vyavahāra file."""
  fm, body = strip_frontmatter(md_text)
  spans = details_common.parse_top_level_details(body)
  tokens: list[dict[str, Any]] = []
  end_num_re = regex.compile(r"॥\s*([०-९]+)[।\.]([०-९]+)\s*॥\s*$")

  def _flush_outside_chunk(raw_chunk: str) -> None:
    if not raw_chunk.strip():
      return
    cur_verse_lines: list[str] = []

    def _emit_verse_lines() -> None:
      nonlocal cur_verse_lines
      if not cur_verse_lines:
        return
      joined = _clean_brhaspati_raw_verse("\n".join(cur_verse_lines))
      m = end_num_re.search(joined)
      tokens.append({
        "kind": "verse",
        "vp_body": joined,
        "mulam_body": joined,
        "ch_num": int(m.group(1).translate(_ASCII_DIGITS)) if m else chapter_num,
        "v_num": int(m.group(2).translate(_ASCII_DIGITS)) if m else None,
      })
      cur_verse_lines = []

    for ln in raw_chunk.splitlines():
      s = ln.strip()
      if not s:
        if cur_verse_lines and end_num_re.search(cur_verse_lines[-1]):
          _emit_verse_lines()
        continue
      if s == "## काण-खञ्जादीनां तथा":
        continue
      if s.startswith("## ") or (s.startswith("[") and "प्।" in s):
        _emit_verse_lines()
        tokens.append({"kind": "raw", "text": s})
        continue
      cur_verse_lines.append(ln)
      if end_num_re.search(s):
        _emit_verse_lines()
    _emit_verse_lines()

  pos = 0
  si = 0
  while si < len(spans):
    s, e, title, det_body = spans[si]
    _flush_outside_chunk(body[pos:s])
    st = title.strip()
    if st.startswith("विश्वास-प्रस्तुतिः"):
      vp_body = _clean_brhaspati_raw_verse(det_body)
      mulam_body = vp_body
      pos_after = e
      if si + 1 < len(spans) and not body[e : spans[si + 1][0]].strip():
        next_title = spans[si + 1][2].strip()
        if next_title.startswith("मूलम्"):
          mulam_body = _clean_brhaspati_raw_verse(spans[si + 1][3])
          pos_after = spans[si + 1][1]
          si += 1
        elif next_title == "सर्वाष् टीकाः":
          sub_spans = details_common.parse_top_level_details(spans[si + 1][3])
          for _, _, sub_t, sub_b in sub_spans:
            if sub_t.strip().startswith("मूलम्"):
              mulam_body = _clean_brhaspati_raw_verse(sub_b)
              break
          pos_after = spans[si + 1][1]
          si += 1
      m = end_num_re.search(vp_body)
      tokens.append({
        "kind": "verse",
        "vp_body": vp_body,
        "mulam_body": mulam_body,
        "ch_num": int(m.group(1).translate(_ASCII_DIGITS)) if m else chapter_num,
        "v_num": int(m.group(2).translate(_ASCII_DIGITS)) if m else None,
      })
      pos = pos_after
    else:
      tokens.append({"kind": "raw", "text": body[s:e]})
      pos = e
    si += 1
  _flush_outside_chunk(body[pos:])
  return fm, tokens


def upgrade_brhaspati_bucket(
  chapter_files: list[tuple[int, str]],
  buhler_units: list[BuhlerUnit],
  *,
  translator_title: str = "Jolly",
  min_score: float = 2.8,
) -> tuple[list[str], list[AlignedStep], list[BuhlerUnit]]:
  """Jointly align one or more Bṛhaspati topic files against a shared Jolly section bucket."""
  parsed_files = [_tokenize_brhaspati_chapter(md, chapter_num=ch) for ch, md in chapter_files]
  clusters: list[SanskritCluster] = []
  file_verse_offsets: list[tuple[int, int]] = []
  for _, tokens in parsed_files:
    start_idx = len(clusters)
    for tok in tokens:
      if tok["kind"] == "verse":
        clusters.append(
          SanskritCluster(idx=len(clusters), sutra_num=tok["v_num"], sanskrit_text=tok["vp_body"])
        )
    file_verse_offsets.append((start_idx, len(clusters)))

  all_steps = align_reordered_verses(
    clusters, buhler_units, min_score=min_score, emit_unmatched=True
  )
  verse_steps = [st for st in all_steps if st.cluster_indices]
  matched_b_labels = {lbl for st in verse_steps for lbl in st.buhler_labels}
  unmatched_buhlers = [b for b in buhler_units if b.label not in matched_b_labels]

  rebuilt_files: list[str] = []
  for (fm, tokens), (start_vi, _) in zip(parsed_files, file_verse_offsets):
    out_parts: list[str] = [fm.strip()] if fm.strip() else []
    vi = start_vi
    last_v_num = 0
    for tok in tokens:
      if tok["kind"] == "raw":
        out_parts.append(tok["text"])
        continue
      step = verse_steps[vi]
      vp_body = tok["vp_body"]
      mulam_body = tok["mulam_body"]
      v_num = tok["v_num"] or (last_v_num + 1)
      last_v_num = v_num
      ch_dev = to_dev_digits(tok["ch_num"])
      v_dev = to_dev_digits(v_num)
      incipit = commentary_helper.extract_prastuti_incipit(vp_body, strip_svaras=False)
      vp_title = f"विश्वास-प्रस्तुतिः - {ch_dev}.{v_dev} {incipit}".strip()
      out_parts.append(f"<details open><summary>{vp_title}</summary>\n\n{vp_body}\n</details>")

      inner: list[str] = []
      if step.buhler_bodies:
        inner.append(
          f"<details><summary>{translator_title}</summary>\n\n{step.buhler_bodies[0]}\n</details>"
        )
      inner.append(f"<details><summary>मूलम्</summary>\n\n{mulam_body}\n</details>")
      out_parts.append(
        "<details><summary>सर्वाष् टीकाः</summary>\n\n" + "\n\n".join(inner) + "\n</details>"
      )
      vi += 1
    rebuilt_files.append("\n\n".join(out_parts) + "\n")

  return rebuilt_files, verse_steps, unmatched_buhlers


def upgrade_brhaspati_chapter(
  md_text: str,
  buhler_units: list[BuhlerUnit],
  *,
  chapter_num: int,
  translator_title: str = "Jolly",
  min_score: float = 2.8,
) -> tuple[str, list[AlignedStep], list[BuhlerUnit]]:
  """Upgrade one Bṛhaspati vyavahāra chapter file with Jolly via bipartite matching."""
  rebuilt_list, steps, unmatched = upgrade_brhaspati_bucket(
    [(chapter_num, md_text)],
    buhler_units,
    translator_title=translator_title,
    min_score=min_score,
  )
  return rebuilt_list[0], steps, unmatched

