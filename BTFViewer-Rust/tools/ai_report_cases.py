"""The corpus of tools/ai_report_dump.py: `cases(env)` yields
`{"id", "kind", "in"}` dicts. `env` has `scratch` (a folder files may be
written to), `sans` (the UI font family Python resolved) and `fold_id`
(Python's `_ev_fold_id`). This file holds the Mermaid cases; the Markdown
ones are in ai_report_cases_md.py and the conversation / report / export
ones in ai_report_cases_export.py.

Kinds and their inputs are documented where ai_report_dump.py runs them
(`run_pure`, `run_export`).
"""

# ---------------------------------------------------------------------------
# Mermaid sources
# ---------------------------------------------------------------------------

SEQ = {
    "basic": """sequenceDiagram
  autonumber
  participant L as Low[266] (Core 0)
  participant M as Med[267] (Core 0)
  participant H as High[268] (Core 0)
  L->>Mutex(0x80018700): take
  M->>Core 0: runs work
  H->>Mutex(0x80018700): take (Blocked)
  Note over L: Kernel boosts Low -> Pri 4
  L->>Mutex(0x80018700): give
  H->>Mutex(0x80018700): acquires lock
""",
    "arrows": """sequenceDiagram
title Every arrow kind
A-->>B: dashed open
A->>B: solid open
A->B: solid
A--xB: dashed cross
A-xB: cross
A-->B: dashed
B->>A: back
A->>A: self message
B-->>B:self dashed
""",
    "notes": """sequenceDiagram
participant A
participant B as Second one
Note over A: over A
Note left of B: left of B
Note right of A: right of A
note OVER A,B: spans two, takes the first
Note over C: makes participant C
Note over A:
Note over A: this note text is much longer than forty characters and is cut in the box
Note over B: short
""",
    "long": """sequenceDiagram
participant VeryLongParticipantNameThatExceedsTwentyEightCharacters
participant X as A label that is definitely longer than twenty-eight characters
VeryLongParticipantNameThatExceedsTwentyEightCharacters->>X: a message that runs well past the forty-eight character limit of the text
X-->>VeryLongParticipantNameThatExceedsTwentyEightCharacters: ok
""",
    "implicit": "sequenceDiagram\nA->>B:first\nB->>C :  second  \nC ->> A: third\nA->>B: \n",
    "jump": """sequenceDiagram
participant T as Task[12] jump:1500
participant U as jump:2500.25
T->>U: at jump:1500 then jump:99999999999999999999999
Note over T: see jump:42
""",
    "html": """sequenceDiagram
participant A as <b>Bold & "quoted" 'single'</b>
participant B as R&D <tag>
A->>B: x < y && y > z "q" 'a'
Note over A: <script>alert(1)</script>
""",
    "unicode": """sequenceDiagram
participant 低 as 低優先權[266]（核心 0）
participant 高 as 高優先權[268]
低->>高: 取得互斥鎖 — détente ñandú
Note over 高: 核心提升優先權 🚀
高-->>低: 釋放
""",
    "redefine": """sequenceDiagram
A->>B: first
participant A as Alpha[1]
participant B as   Beta   
participant A as
participant B as Core_2
A->>B: second
""",
    "comment_first": "%% a comment\n\n   \nSEQUENCEDIAGRAM\n%% inner comment\nA->>B: x\n",
    "separators": "sequenceDiagram\r\nA->>B: crlf\rB->>A: cr\u2028A->>B: ls\x0cB->>A: ff\x1cA->>B: fs\x85B->>A: nel\x0bA->>B: vt",
    "turkish": "sequenceDiagram\npart\u0131c\u0131pant A as \u0130stanbul\nPARTICIPANT B as Upper\nNote r\u0131ght of A: dotless\nA->>B: x\n",
    "ignored": """sequenceDiagram
this line matches nothing
participant
A - B: no arrow
loop every tick
A->>B: inside
end
activate A
""",
    "empty": "sequenceDiagram\n",
    "empty2": "sequenceDiagram\n\n%% nothing\nautonumber\ntitle Nothing here\n",
    "many": "sequenceDiagram\n" + "".join(f"participant P{i} as Task{i}[{i}]\n" for i in range(10))
            + "".join(f"P{i}->>P{(i * 3 + 1) % 10}: hop {i}\n" for i in range(14)),
    "wide_note": "sequenceDiagram\nA->>B: x\nNote over A: 0123456789012345678901234567890123456789\n",
    "mid_note": "sequenceDiagram\nA->>B: x\nNote over A: 0123456789012345678\nNote over B: 01234567890123456789012\n",
    "one": "sequenceDiagram\nparticipant Solo\n",
    # A note whose participant is empty: no participant is made for it.
    "note_nobody3": "sequenceDiagram\nA->>B: x\nNote over , B: nobody\nB->>A: y\n",
    "tight": "sequenceDiagram\nactor L as \"SM[46]\"\nparticipant H as SM[47]<br/>idle\nL->>+H: take\nH-->>-L: \"give\"\nIdle-x->>H: a\nA-->B: b\nA--xB: c\nA-xB: d\nA->>a:b: e\nNote over L,H: one<BR>two\n",
    "note_nobody": "sequenceDiagram\nNote over , x: nobody\n",
    "note_nobody2": "sequenceDiagram\nNote left of  : blank name\nNote over ,: comma only\n",
    "ws_names": "sequenceDiagram\nparticipant  A\u00a0B   as   Spaced   Label  \nA\u00a0B->>C: nbsp splits\n",
}

FLOW = {
    "basic": """graph TD
  A[Start] --> B(Process)
  B --> C{Decision}
  C -->|yes| D[Done]
  C -- no --> A
""",
    "shapes": """flowchart LR
  A[Square]
  B(Round)
  C{{Hexagon}}
  D{Diamond}
  E
  F[  padded  ]
  G[ ]
""",
    "labels": """flowchart TD
A[Low[266]] --> B[High[268]]
N1[CS20] -->|migrates 12 times and more text| N2[Core_1]
N2 -- short --> N3(Core 0)
N3 -- a very long edge label here --> N1
""",
    "wrap": """graph LR
A[This is a rather long node label that must wrap over several lines] --> B[Supercalifragilisticexpialidocious_and_more_without_spaces]
B --> C[short]
C --> D[twenty-two characters!]
D --> E[twenty-three characters!!]
""",
    "many": "graph TD\n" + "".join(f"N{i}[Node number {i}] --> N{i + 1}\n" for i in range(9)),
    "reverse": "graph TD\nCore_0 -->|12| Core_1\nCore_1 -->|9| Core_0\nCore_0 --> Core_2\nCore_2 --> Core_2\n",
    "selfloop": "graph TD\nA[Only] --> A\n",
    "jump": "flowchart TD\nF[Finding at jump:1200] --> E0[Evidence jump:3400.5]\nE0 --> H1[Task[7] blocked]\nH1 --> S0[see jump:1200 again]\n",
    "style": """graph TD;
%% comment
style A fill:#f9f,stroke:#333
A[One];
B[Two];
A --> B;
STYLE B fill:#fff
""",
    "bad": """graph TD
A --> B --> C
A ==> D
A -.-> E
this is not valid
subgraph one
X --> Y
end
A[unclosed
B(unclosed
""",
    "html": "graph TD\nA[<b>x</b> & \"y\" 'z'] -->|a<b & c| B[R&D]\n",
    "unicode": "graph TD\nA[低優先權任務 Low[266] 等待互斥鎖很久很久很久很久很久] -->|阻塞| B[高優先權 High[268]]\nB --> C[Ünïcödé wörds äre löng ënöügh tö wräp]\n",
    "redefine": "graph TD\nA --> B\nA[Alpha]\nB[Beta] --> A[Alpha two]\nA[ ] --> B\n",
    "header_only": "graph TD\n",
    "header_only2": "flowchart LR\n%% none\nstyle A fill:#fff\n",
    "upper": "GRAPH TD\nA --> B\n",
    "flow_upper": "Flowchart TB\nA --> B\n",
    "one": "graph TD\nSolo\n",
    "two": "graph TD\nA\nB\n",
    "five": "graph TD\nA\nB\nC\nD\nE[fifth node on the second row with a long label that wraps]\n",
    "diag": "graph TD\nA[a]\nB[b]\nC[c]\nD[d]\nE[e]\nF[f]\nG[g]\nH[h]\nA --> F\nB --> E\nD --> E\nH --> A\nG --> C\nC --> G\n",
    "tall": "graph TD\nA[one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen] --> B\nB --> C[x]\nC --> D\nD --> E\nE --> A\n",
    "edge_ws": "graph TD\nA   -->   B\nC-->D\nE[e]-->|l|F(f)\nG --  spaced  label  --> H\nI -->|  padded  | J ;\n",
    "separators": "graph TD\r\nA --> B\rB --> C\u2028C --> D\x0cD --> A",
    "comment_first": "%% header comment\n\nflowchart TD\nA --> B\n",
    "numeric": "graph TD\n1 --> 2\n2[Two] --> 3_x\n",
}

FLOW.update({
    "quoted": 'flowchart LR\nA["SM[46]"] -->|"waits for"| B["SM[47]<br/>holds it"]\nB --> C("Low (idle)")\nC --> D{"Late {x}?"}\nE["a" b]\nF[""]\n',
    "nested": "graph TD\nA[SM[46]] --> B[Low[266] on Core_1]\nC[open [here] --> D\nE[[sub]] --> F[a[b[c]]]\n",
    "decision": "graph TD\nA --> B{Late?}\nB{Late?} -->|yes| C{{SM[46]}}\nB -- no --> D(ok);\n",
    "chain": "flowchart LR\nA --> B -.-> C ==> D --- E\nA[x]-->|1|B-->|2|C\nA -->|unclosed B\n",
    "subgraph": "flowchart TD\nsubgraph one\ndirection LR\nA[x] --> B\nend\nclassDef c fill:#fff\nclass A c\nend[The end] --> A\n",
})
OTHER = {
    "pie": "pie title Pets\n\"Dogs\" : 386\n\"Cats\" : 85\n",
    "class": "classDiagram\nAnimal <|-- Duck\n",
    "state": "stateDiagram-v2\n[*] --> Still\n",
    "gantt": "gantt\ntitle A Gantt\n",
    "graph_nospace": "graph\nA --> B\n",
    "graphTD": "graphTD\nA --> B\n",
    "flowchart_nospace": "flowchart\nA --> B\n",
    "empty": "",
    "blank": "   \n\n  ",
    "comment_only": "%% only a comment\n%% another\n",
    "html": "<b>not mermaid</b> & \"quotes\" 'single'\n",
    "sequence_prefix": "sequenceDiagramX\nA->>B: still a sequence diagram by prefix\n",
    "text": "just some text\nover two lines\n",
}

FONTS = ["Arial", "Apple SD Gothic Neo", "He\"lv & <Co>'s"]


def mermaid_cases(env):
    sans = env["sans"]
    for group, table in (("seq", SEQ), ("flow", FLOW), ("other", OTHER)):
        for name, src in table.items():
            base = f"mermaid/{group}/{name}"
            # The export: static light SVG with links.
            yield {"id": f"{base}/svg-light-links", "kind": "mermaid_svg",
                   "in": {"source": src, "interactive": True, "is_dark": False, "font": sans}}
            yield {"id": f"{base}/svg-dark-plain", "kind": "mermaid_svg",
                   "in": {"source": src, "interactive": False, "is_dark": True, "font": "Arial"}}
            yield {"id": f"{base}/block-export", "kind": "mermaid_block",
                   "in": {"source": src, "as_img": False, "zoomable": False, "is_dark": False, "font": sans}}
            yield {"id": f"{base}/block-chat", "kind": "mermaid_block",
                   "in": {"source": src, "as_img": True, "zoomable": True, "is_dark": True, "font": "Arial"}}
            yield {"id": f"{base}/hits", "kind": "mermaid_hits", "in": {"source": src}}
            yield {"id": f"{base}/links", "kind": "mermaid_links", "in": {"source": src}}
    for i, fam in enumerate(FONTS):
        for name, src in (("seq", SEQ["basic"]), ("flow", FLOW["labels"])):
            yield {"id": f"mermaid/font{i}/{name}", "kind": "mermaid_svg",
                   "in": {"source": src, "interactive": True, "is_dark": i % 2 == 0, "font": fam}}
    yield {"id": "mermaid/block/img-no-zoom", "kind": "mermaid_block",
           "in": {"source": FLOW["basic"], "as_img": True, "zoomable": False, "is_dark": False, "font": sans}}
    yield {"id": "mermaid/block/svg-zoom", "kind": "mermaid_block",
           "in": {"source": SEQ["basic"], "as_img": False, "zoomable": True, "is_dark": True, "font": sans}}
    labels = [
        "", "   ", "short", "exactly twenty-two chr", "exactly twenty-three ch", "a b c d e f g h i j k l m n o p q r s t",
        "Supercalifragilisticexpialidocious", "ab " + "x" * 50, "x" * 22, "x" * 23, "x" * 44, "x" * 45 + " tail",
        "tabs\tand\nnewlines  and   runs", "低優先權任務等待互斥鎖很久很久很久很久很久很久很久很久 tail", "one " + "y" * 21 + " two",
        "aaaaaaaaaaaaaaaaaaaaa b", "aaaaaaaaaaaaaaaaaaaa bb cc", "\u00a0nbsp\u00a0inside\u2003em",
    ]
    for i, lab in enumerate(labels):
        for width in (22, 5, 1):
            yield {"id": f"mermaid/wrap/{i}/{width}", "kind": "wrap", "in": {"label": lab, "max_chars": width}}


def cases(env):
    from ai_report_cases_export import export_cases
    from ai_report_cases_md import markdown_cases

    yield from mermaid_cases(env)
    yield from markdown_cases(env)
    yield from export_cases(env)
