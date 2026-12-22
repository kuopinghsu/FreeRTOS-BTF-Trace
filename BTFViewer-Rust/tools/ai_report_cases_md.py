"""Markdown / HTML-table / html.parser cases of the AI report parity corpus
(see tools/ai_report_cases.py)."""

INLINE = {
    "empty": "",
    "plain": "plain text with <b>html</b> & \"quotes\" 'single' > <",
    "code": "use `xTaskCreate()` and `a<b>&\"c\"` then ``double`` and ` spaced ` and `` and `unclosed",
    "code_jump": "`jump:12.5` ` jump:7 ` `jump:1.` `jump:abc` `range:1/2` ` range:1.5/2.50 ` `range:1/` `jump:1 jump:2`",
    "bold": "**bold** __bold2__ **a**b** **** ***** ****** __ __ ___x___ **a\nb** **un closed __mixed** x__",
    "italic": "*it* _it2_ * not * a*b*c snake_case_name _a_b_ *a**b* **a*b** *a *b* c* _ _ __a_ *x",
    "nested": "***both*** **bold *inner* text** *it **inner** text* __b _i_ b__ _i __b__ i_",
    "stars": "2 * 3 * 4 = 24 and 2*3*4 and a ** b ** c and * and ** and *** and _ and __",
    "links": "[a](http://x.y/z?a=1&b=2) [b](https://x.y/\"q\") [c](mailto:a@b.c) [d](ftp://no) [e](javascript:alert(1)) [f]( HTTP://UP.CASE ) [g](relative/path)",
    "links_btf": "[j](btfjump:time/12.5) [r](btfrange:1/2) [h](btfhyp:1) [s](btfscope:cursor) [x](btfexp:1) [n](btfnext:do%20it) [t](btftool:set_cursors) [st](btfstats:section/wcet)",
    "links_highlight": "[a](btfhighlight:Low[266]) [b](btfhighlight:task/High%5B268%5D) [c](btfhighlight://task/A%20B) [d](BTFHIGHLIGHT:Task/x) [e](btfhighlight:) [f](btfhighlight:///x//y) [g](btfhighlight:task/) [h](btfhighlight:%E4%BD%8E%zz%41) [i](btfhighlight:a b&c<d>)",
    "links_odd": "[](http://empty) [x]() [a]b](http://x) [[n]](http://x) [l](http://x)y) [multi\nline](http://x) [**b**](http://x) [`c`](http://x) [j](jump:5) ![img](http://i.png)",
    "link_text": "[**bold** label <b>](http://x) and [un](safe) **bold after** [jump:5](http://x) [x](http://jump:5)",
    "jump": "at jump:12.5, jump:0, jump:007.250, jump:1., jump:.5, jump:1e3, JUMP:5, xjump:9jump:10, jump:12345678901234567890.123456789",
    "range": "range:1/2 range:1.5/2.5 range:10/5 range:1/ range:/2 range:1/2/3 range:0/0 range:1.0/2.00 Range:1/2 jump:1/2",
    "mix": "**jump:5** *range:1/2* `code` **`code in bold`** _[l](http://x)_ jump:1`jump:2`jump:3",
    "placeholder": "\x00MD0\x00 `a` \x00MD1\x00 jump:5 \x00MD0\x00 `\x00MD2\x00` **x**",
    "placeholder2": "`\x00MD1\x00` `b` \x00MD5\x00",
    "unicode": "低優先權任務 **粗體** *斜體* `程式碼` [連結](https://例え.jp/パス) jump:5 émoji 🚀 ①②③ ٣٤ İı",
    "entities": "&amp; &lt; &#65; &nbsp; a & b < c > d",
    "long": ("word " * 400) + "**end** " + "x" * 3000 + " jump:99",
    "ctrl": "tab\there \x0b vt \x0c ff \x1c fs \x1f us \x7f del \u00a0 nbsp \u2028 ls \u3000 wide",
    "underscores": "__init__ and my_var_name and _private and trailing_ and __dunder__ and a__b__c",
    "asterisk_lines": "*a*\n*b*\n**c\nd**\n*e\nf*",
    "escape_like": "\\*not\\* \\_not\\_ \\`not\\` \\[x\\](http://y) a\\|b",
    "huge_jump": "jump:" + "9" * 400 + " and range:" + "1" * 320 + "/2 and `jump:" + "7" * 310 + "`",
}

SAN_TABLES = {
    "basic": "<table><tr><th>A</th><th>B</th></tr><tr><td>1</td><td>2</td></tr></table>",
    "attrs": "<table border=1 class=\"x\" onclick=\"evil()\"><thead><tr><th align=\"CENTER\" colspan=\"2\" onmouseover=x>H</th></tr></thead><tbody><tr><td align=right rowspan='3'>a</td><td align=\"justify\" colspan=\"0\">b</td><td colspan=\"33\">c</td><td colspan=\"32\" rowspan=\"1\">d</td></tr></tbody><tfoot><tr><td colspan=2>f</td></tr></tfoot></table>",
    "spans": "<table><tr><td colspan=\"²\">sup</td></tr></table>",
    "spans2": "<table><tr><td colspan=\"٣\">arabic</td><td rowspan=\"007\">z</td><td colspan=\"1.5\">f</td><td colspan=\"-1\">n</td><td colspan=\" 2 \">sp</td><td colspan>none</td><td colspan=\"\">empty</td><td rowspan=\"１２\">fullwidth</td><td COLSPAN=3 Align=Left>up</td></tr></table>",
    "spans3": "<table><tr><td colspan=\"" + "9" * 30 + "\">big</td></tr></table>",
    "spans4": "<table><tr><td colspan=\"" + "1" * 4301 + "\">huge</td></tr></table>",
    "spans5": "<table><tr><td colspan=\"" + "0" * 4300 + "\">zeros</td><td colspan=\"①\">circled</td></tr></table>",
    "skip": "<table><tr><td>a<script>alert(1)</script>b<style>p{}</style>c<svg><circle/></svg>d<iframe src=x>inner</iframe>e<object>o</object>f<embed>g</embed>h<link>i</link>j<meta>k</meta>l</td></tr></table>",
    "skip_unbalanced": "<table><tr><td>a<object>hidden<td>still hidden</td></object>shown</object>also<meta>gone forever</td></tr></table>",
    "br": "<table><tr><td>a<br>b<br/>c<BR />d</br>e<script><br></script><br/></td></tr></table>",
    "caption": "<table><caption>Cap <b>bold</b> **md** jump:5</caption><tr><td>`code` *i* [l](http://x)</td></tr></table>",
    "other_tags": "<table><tr><td><b>b</b><i>i</i><a href=\"javascript:x\">a</a><p>p</p><div>d</div><span style=\"x\">s</span><img src=x onerror=y><input value=1></td></tr></table>",
    "entities": "<table><tr><td>&amp; &lt;x&gt; &#65;&#x42; &nbsp;| &copy &notit; &unknown; &#0; &#128; &#x110000; &#xD800; &#1; &amp;amp; &</td></tr></table>",
    "entity_attr": "<table><tr><td align=\"&#108;eft\" colspan=\"&#50;\">a</td><td align=\"right&amp\" colspan=\"1&#48;\">b</td><td align=\"cen&#116;er\">c</td></tr></table>",
    "no_table": "<tr><td>x</td></tr>",
    "not_table": "<tablet>x</tablet>",
    "empty": "",
    "text_only": "just text & stuff",
    "self_closing": "<table/><tr/><td/>x",
    "self_closing_skip": "<table><tr><td>a<script/>b<svg/>c</td></tr></table>",
    "upper": "<TABLE><TR><TD ALIGN=\"Right\">X</TD></TR></TABLE>",
    "unclosed": "<table><tr><td>a",
    "unclosed_tag": "<table><tr><td>a</td></tr></table",
    "unclosed_tag2": "<table><tr><td align=\"left>a</td></tr></table>",
    "unclosed_tag3": "<table><tr><td>a<td x='y",
    "comment": "<table><!-- c --><tr><td>a<!--x-->b<!-->c<!--->d<!----!>e<!-- unterminated</td></tr></table>",
    "decl": "<!DOCTYPE html><table><?pi x?><tr><td><![CDATA[x<y]]>a<!x>b</td></tr></table>",
    "lt": "<table><tr><td>a < b <= c <3 <- <> </> </ > <1 <a</td></tr></table>",
    "script_content": "<table><tr><td><script>if (a<b && c>d) { x = \"</td>\"; }</script>after</td></tr></table>",
    "script_unclosed": "<table><tr><td>a<script>never closed </td></tr></table>",
    "title_textarea": "<table><tr><td><title>T &amp; <b>x</b></title><textarea>ta &lt; <td></textarea>z</td></tr></table>",
    "plaintext": "<table><tr><td>a<plaintext>everything </td></tr></table> &amp; is text",
    "xmp": "<table><tr><td><xmp>&amp;<b></xmp><noembed>&lt;</noembed><noframes><td></noframes>q</td></tr></table>",
    "nested": "<table><tr><td><table><tr><td>inner</td></tr></table></td></tr></table>",
    "whitespace": "  <table >\n <tr\n>\n<td\talign = \"left\"\n>  a  \n b </td >\n</tr >\n</table\n>  ",
    "slashes": "<table/ ><tr / x><td/ align=left/>a</td/></tr x y=z></table foo>",
    "quotes": "<table><tr><td align='left'>a</td><td align=left'>b</td><td align=\"left\"x>c</td><td align=left\"colspan=2>d</td><td a='1'b=\"2\"align=left>e</td></tr></table>",
    "eq": "<table><tr><td =x align=left>a</td><td align==left>b</td><td align= left>c</td><td align =left>d</td><td align = 'left' colspan = 2>e</td><td align='left>f</td></tr></table>",
    "junk": "<table><tr><td a\"b>x</td><td <>y</td><td a=\"b\"\"c\">z</td></tr></table>",
    "dup_attr": "<table><tr><td align=left align=right colspan=2 colspan=3>a</td></tr></table>",
    "md_in_data": "<table><tr><td>**b** *i* `c` jump:5 range:1/2 [l](https://x) | pipe</td></tr></table>",
    "amp_end": "<table><tr><td>tail &am",
    "amp_end2": "<table><tr><td>tail &amp",
    "amp_end3": "<table><tr><td>tail &#6",
    "amp_end4": "<table><tr><td>x</td></tr></table>tail & ",
    "long_ref": "<table><tr><td>&" + "a" * 40 + "; &" + "#" + "9" * 40 + "; &#x" + "f" * 40 + ";</td></tr></table>",
    "huge_ref": "<table><tr><td>&#" + "1" * 4301 + ";</td></tr></table>",
    "huge_ref_attr": "<table><tr><td align=\"&#" + "1" * 4301 + ";\">x</td></tr></table>",
    "non_ascii": "<table><tr><td align=\"ＬＥＦＴ\">表 &eacute; é İ</td><TD ALIGN=\"LEFT\">Kelvin K</TD><tD>ſ</tD></tr></table>",
    "tag_i": "<TABLE><tr><td>dotless</td></tr></table><table><İ>x</İ></table>",
    "end_only": "</table></tr></td>x<table>",
    "lone": "<",
    "lone2": "<table><",
    "lone3": "<table></",
    "lone4": "<table><a",
    "lone5": "<table>&",
    "lone6": "<table><!",
    "lone7": "<table><?",
    "lone8": "<table></x",
    "lone9": "<table><!-",
    "cr": "<table>\r\n<tr>\r<td>a\r\nb</td></tr></table>",
}

UNESCAPE = [
    "", "plain", "&amp;", "&amp", "&AMP;", "&Amp;", "&lt;&gt;&quot;&apos;", "&#65;", "&#65", "&#x41;", "&#X41", "&#0;", "&#00065;",
    "&#128;", "&#x80;", "&#150;", "&#159;", "&#x9f;", "&#1;", "&#8;", "&#9;", "&#11;", "&#12;", "&#13;", "&#14;", "&#31;", "&#127;",
    "&#x7f;", "&#xD800;", "&#xDFFF;", "&#xE000;", "&#xFDD0;", "&#xFDEF;", "&#xFFFE;", "&#xFFFF;", "&#x1FFFE;", "&#x10FFFF;",
    "&#x110000;", "&#1114112;", "&#99999999999999999999999999999999999999999;", "&#x" + "f" * 100 + ";", "&#" + "9" * 4300 + ";",
    "&#" + "9" * 4301 + ";", "&#" + "0" * 4301 + "65;", "&#x" + "0" * 5000 + "41;",
    "&notit;", "&notin;", "&not", "&no", "&n", "&;", "&", "&&amp;&", "&#;", "&#x;", "&#xg;", "&# 65;", "&unknown;", "&ampere",
    "&ampamp;", "&ltx", "&copy2024", "&Eacute;&eacute;&EACUTE;", "&NotEqualTilde;", "&acE;", "&bne;", "&fjlig;", "&ThickSpace;",
    "&nbsp;x&nbsp", "&hellip;&mdash;&ndash;", "a&b=c&d;e", "&a b", "&amp;amp;", "&#38;amp;", "&lt&gt", "&ĀB;", "&日本;", "&é;",
    "&" + "a" * 32 + ";", "&" + "a" * 33 + ";", "&amp" + "x" * 40, "&CounterClockwiseContourIntegral;", "&CounterClockwiseContourIntegralX",
    "tab&\tx", "nl&\nx", "ff&\x0cx", "lt&<x", "hash&#x", "&#٣;", "&#x٣;", "&#６５;", "text &gt; more &#x1F680; end",
]

HTMLPARSE = dict(SAN_TABLES)
HTMLPARSE.update({
    "p_attrs": "<p a b=1 c='2' d=\"3\" e= f = g h=''i=\"\">x</p>",
    "p_attr_ents": "<a href=\"?a=1&amp;b=2&c=3&lt=4&lt;&copy;&copyx&#65;&#x42;&#;&notit;&not=1&amp=2\" title='&quot;q&quot; &apos;'>l</a>",
    "p_attr_ws": "<a\thref\n=\r\n'x'\x0ctitle = y >l</a >",
    "p_attr_noquote": "<a href=x/y/ title=a\"b c='d\"e' f=`g`>",
    "p_attr_slash": "<a / href / = x //>t<b/c/d=e/>u<br/ >v<br / >",
    "p_attr_gt": "<a title=\"a>b\" x='c>d' y=e>f>text",
    "p_attr_lt": "<a title=<b>>x",
    "p_attr_openquote": "<a title=\"never closed >text</a> more",
    "p_attr_openquote_ws": "<a title= \"never closed >text</a> more",
    "p_attr_openquote_ws2": "<a title=   'never >t</a> 'later' > z",
    "p_attr_eq_end": "<a title=>x<b title= >y<c =>z",
    "p_tagnames": "<a1-b:c.d_e>x</a1-b:c.d_e><A\u00e9\u0130>y</A\u00e9\u0130><a\x00b>z<a<b>w",
    "p_end_attrs": "</a b=c>x</a/>y</ a>z</a\n>w</>v</1>u</a",
    "p_end_junk": "</a href=\"x>y\">z</a 'q>r'>s",
    "p_comments": "a<!--b-->c<!-->d<!--->e<!--f--!>g<!--h--\n>i<!--j-- >k<!-- l -- m -->n<!--o",
    "p_comment_eof": "a<!--b",
    "p_comment_eof2": "a<!--b--",
    "p_decls": "<!DOCTYPE html PUBLIC \"-//W3C//DTD\" [x]>a<!ELEMENT br EMPTY>b<!>c<! >d<!x",
    "p_doctype_eof": "a<!DOCTYPE html",
    "p_cdata": "a<![CDATA[b<c>]]>d<![CDATA[e]]f<![cdata[g]]>h<![CDATA[i",
    "p_pi": "a<?php echo '>' ?>b<?>c<?x",
    "p_script": "<script type=\"x\">a<b></c><!--d--></SCRIPT >e<script>f</scriptx>g</script\n>h",
    "p_script_eof": "<script>a</scrip",
    "p_script_eof2": "<script>a &amp; b</script",
    "p_style": "<style>a &amp; <b></style>&amp;",
    "p_textarea": "<textarea>a &amp; <b> &lt;/textarea&gt;</textarea>&amp;<title>x<y>&gt;</TITLE>z",
    "p_textarea_eof": "<textarea>a &amp; b &am",
    "p_plaintext": "a<plaintext>b</plaintext>&amp;<c>",
    "p_cdata_selfclose": "<script/>a<b>&amp;</script>c<style />d<e>",
    "p_nested_cdata": "<xmp><script></xmp></script><iframe>x</xmp></iframe>y",
    "p_charrefs": "a&amp;b&lt;c&#65;d&#x42;e&notit;f&unknown;g&h&;i& j&#k&#;l&#x;m",
    "p_charref_eof": "a &amp",
    "p_charref_eof2": "a &#6",
    "p_charref_eof3": "a &" + "x" * 33,
    "p_charref_eof4": "a &" + "x" * 34,
    "p_charref_eof5": "a &am; b &" + "y" * 10,
    "p_charref_eof6": "a &x y &z",
    "p_charref_eof7": "<p>a &x",
    "p_charref_eof8": "a &x<p>",
    "p_charref_split": "a &am<b>p; c",
    "p_lt": "a<b a<1 a< a<<b> a<=b a<>b a</ b a</>b a<!b a<?b a<",
    "p_lt_eof": "a<b",
    "p_lt_eof2": "a</b",
    "p_lt_eof3": "a</",
    "p_lt_eof4": "a<b c='d",
    "p_lt_eof5": "a<b c=\"d>e",
    "p_lt_eof6": "a<!",
    "p_lt_eof7": "a<!-",
    "p_lt_eof8": "a<?",
    "p_lt_eof9": "a</b c",
    "p_lt_eof10": "a< b",
    "p_startend": "<br/><hr /><a b='c'/><d/e><f e/><g/ >",
    "p_case": "<DIV CLASS=\"Up\" Id=MiXed>X</DiV><\u0130>y",
    "p_ws": " \n<p>\n a \n</p>\n ",
    "p_unicode": "<p title=\"日本語\" データ=値>文 &eacute; 🚀</p>",
    "p_nul": "a\x00b<p\x00>c</p>",
    "p_many": "<a><b><c><d></d></c></b></a>" * 20,
})

MD = {
    "empty": "",
    "blank": "  \n\n \t ",
    "para": "one line",
    "paras": "first paragraph\nsecond line of it\n\nsecond paragraph  \n   indented line\n\n\n\nthird",
    "crlf": "line one\r\nline two\r\rline four\r\n\r\n# heading\r\n- item\r",
    "headings": "# H1\n## H2 **bold**\n### H3 `code`\n#### H4 jump:5\n##### H5 is a paragraph\n#nospace\n#\n# \n#   spaced   out   \n####    four\n## trailing hashes ##",
    "heading_ws": "#\tTab heading\n#\u00a0nbsp heading\n#\u3000wide space heading\n#\x1cfs heading\n# \x0b vt",
    "hr": "---\n***\n___\n-----\n*******\n- - -\n--\n**\n__\n--- x\n---   \n  ---",
    "quote": "> quoted line\n>second\n>  two spaces\n> **bold** and jump:5\n\n>\n> a\n\ntext > not quote\n>> nested\n> > spaced",
    "ul": "- a\n- b **bold**\n* c\n+ d\n-no space\n- \n-  two spaces\n\n* star list\n* jump:5 and `code`\n\n+ plus\n\t- tab indented\n  - nested looking\n    - deeper",
    "ol": "1. one\n2. two\n3. three\n\n5. five\n6. six\n\n1. a\n1. b\n1. c\n\n3. x\n7. y\n8. z\n\n0. zero\n1. one\n\n0. z\n0. z2\n5. five\n6. six",
    "ol_edge": "007. bond\n8. next\n\n1.no space\n1) paren\n\n10. ten\n12. twelve\n11. eleven\n\n٣. arabic three\n٤. four\n\n1.\ttab\n2.\u00a0nbsp\n\n99999999999999999999999. big\n100000000000000000000000. bigger\n\n2. two\n1. one\n\n1. \n2. x",
    "ol_unicode_digits": "１. fullwidth one\n２. two\n\n1٣. mixed thirteen\n14. fourteen\n\n०. devanagari zero\n१. one\n२. two",
    "list_mix": "- a\n1. one\n- b\n\n1. one\n- bullet\n2. two\n\n- a\n\n- b\ntext after\n- c\ntext\n1. n\ntext",
    "list_para": "intro text\n- item 1\n- item 2\nouttro text\n1. n1\nmore text\n> quote\ntext",
    "fence": "```\nplain code <b> & \"x\"\n```\n\n```python\ndef f():\n    return 1 < 2\n```\n\n```  js  \nlet a;\n```\n\n```c++ <x> \"y\" 'z'\n&&\n```",
    "fence_edge": "text before\n```\ncode\n``` trailing text ends too\nafter\n\n   ```indented\n   code\n   ```\n\n````four\nx\n````\n\n```\n\n\n```\n\n```empty\n```",
    "fence_unclosed": "para\n```rust\nlet a = 1;\n\n# not heading\n- not list",
    "fence_only": "```",
    "fence_in_para": "a\n```\nb\n```\nc",
    "fence_md_inside": "```md\n# h\n**b** `c` jump:5 <details>\n| a | b |\n|---|---|\n```",
    "fence_tilde": "~~~\nnot a fence\n~~~",
    "mermaid_fence": "```mermaid\ngraph TD\nA[Start] --> B[End]\n```\n\n```Mermaid\nsequenceDiagram\nA->>B: hi\n```\n\n```MERMAID  \npie\n```\n\n```mermaid\n```\n\n```mermaid x\ngraph TD\nA-->B\n```",
    "mermaid_unclosed": "text\n```mermaid\nsequenceDiagram\nparticipant A\nA->>A: self jump:5",
    "mermaid_bare": "graph TD\nA --> B\nB --> C\n\ntext after\n\nflowchart LR\nX[One] --> Y[Two]\n# heading stops it\n\nsequenceDiagram\nA->>B: msg\n- list stops it\n\nSEQUENCEDIAGRAM\nA->>B: upper\n1. numbered stops",
    "mermaid_bare_edge": "graphs are nice\ngraph\nflowchart-x\nflowchart_x is a word\ngraph: colon\n\ngraph TD\nA-->B\n```\ncode after bare\n```\n\ngraph TD\n\nflowchart\n# first line check",
    "mermaid_bare_first": "graph TD\n- A\nB --> C",
    "mermaid_bare_in_para": "some text\ngraph LR\nA --> B\nmore\n\nsequenceDiagram is mentioned in prose",
    "mermaid_bare_turkish": "SEQUENCEDİAGRAM\nA->>B: dotted\n\nsequencedıagram\nA->>B: dotless\n\ngraphé\nflowchart٣",
    "details": "<details>\n<summary>Title</summary>\nbody text\n</details>\n\n<details open>\n<summary>Open **bold**</summary>\n\n- a\n- b\n\n</details>\n\n<details class=\"ai-ev-fold ai-ev-fold-l2\">\n<summary>Level 2</summary>\nx\n</details>\n<details class=\"ai-ev-fold ai-ev-fold-l1\" open=\"open\">\n<summary>Level 1 jump:5</summary>\ny\n</details>",
    "details_nested": "<details class=\"ai-ev-fold\">\n<summary>Outer</summary>\nouter body\n<details>\n<summary>Inner</summary>\ninner body\n<details open>\n<summary>Innermost</summary>\ndeep\n</details>\n</details>\n<details class=\"ai-ev-fold-l1\">\n<summary>Inner forced l1</summary>\nz\n</details>\nafter inner\n</details>\nafter outer",
    "details_edge": "<details>\nno summary here\n</details>\n\n<details>\n<summary></summary>\n<summary>Second summary</summary>\n<summary>Third stays</summary>\n</details>\n\n<details>\n<summary>Unterminated\nbody\n\n<DETAILS OPEN>\n<SUMMARY>Upper</SUMMARY>\nx\n</DETAILS>   \n</details> trailing text\n</details>",
    "details_edge2": "<detailsx>\n<summary>not details</summary>\n</detailsx>\n\n<details-x>\n<summary>dash is a boundary</summary>\nq\n</details>\n\n<details>text on the line open\n<summary>  spaced  </summary>  \n</details>\n\n<details opened reopen>\n<summary>not open</summary>\nx\n</details>\n\n<details data-x=\"is-open-now\">\n<summary>open by substring word</summary>\nx\n</details>",
    "details_inline_summary": "<details><summary>Same line</summary>\nbody\n</details>\n\n<details>\n<summary>S</summary> trailing\nbody\n</details>\n\n<details>\n  <summary>Indented</summary>\n  body\n  </details>",
    "details_content": "<details open>\n<summary>Rich</summary>\n\n# heading\n\n| a | b |\n|--:|:--|\n| 1 | 2 |\n\n```mermaid\ngraph TD\nA-->B\n```\n\n```\ncode\n</details>\n```\n\n> quote\n\n</details>",
    "details_eof": "<details>",
    "details_empty": "<details>\n</details>\n<details open>\n<summary>Only summary</summary>\n</details>",
    "details_l2_words": "<details class=\"xai-ev-fold-l2\">\n<summary>not l2 (no boundary)</summary>\nx\n</details>\n<details class=\"AI-EV-FOLD-L2\">\n<summary>upper l2</summary>\nx\n</details>\n<details class=\"ai-ev-fold-l2x ai-ev-fold-l1\">\n<summary>l1 wins</summary>\nx\n</details>\n<details class=\"ai-ev-fold-l1 ai-ev-fold-l2\">\n<summary>l2 wins</summary>\nx\n</details>",
    "details_unicode_boundary": "<detailsé>\n<summary>é is a word character</summary>\n</detailsé>\n\n<details open²>\n<summary>² is a word character</summary>\nx\n</details>\n\n<details open\u0301>\n<summary>a combining mark is not</summary>\nx\n</details>",
    "table": "| Task | WCET | Notes |\n|------|-----:|:-----:|\n| Low[266] | 12.5 | **bold** |\n| High[268] | 3 | `code` jump:5 |\n| a \\| b | x | [l](https://x) |",
    "table_aligns": "| l | r | c | d | e |\n|:--|--:|:-:|---|:-|\n| 1 | 2 | 3 | 4 | 5 |\n\na | b\n-|-\n1 | 2\n\n| a | b |\n| - | :-: |\n| 1 |\n| 1 | 2 | 3 | 4 |\n|   |   |",
    "table_edge": "| only header |\n|---|\n\n| h1 | h2 |\n|----|----|\n| r1 | x |\n|----|----|\n| r2 | y |\nno pipe ends table\n| not | a table |\n\n| a | b |\n|---|---|\n| 1 | 2 |\n# heading ends | table\n| a | b |\n|---|---|\n| x | y |\n```\ncode | fence\n```",
    "table_sep_edge": "| a | b |\n| -- - | - - |\n| spaced dashes are fine |\n\n| a | b |\n|:|:|\nnot sep\n\n| a | b |\n|---|\n| fewer sep cells | x | y |\n\n| a |\n|---|---|---|\n| more sep cells | 2 | 3 |\n\n| a | b |\n|===|===|\n\n| a | b |\n||\n\n| a | b |\n|---||\n\n---|---\n---|---\nx|y",
    "table_escaped": "| a \\| b | c \\\\| d | e\\|\n|---|---|---|\n| \\| | \\|\\| | x \\|\n| end escaped \\|\n| `a|b` | **x|y** | z |",
    "table_html_end": "| a | b |\n|---|---|\n| 1 | 2 |\n<table><tr><td>| html | table</td></tr></table>\n| c | d |\n|---|---|\n| 3 | 4 |",
    "table_in_para": "intro\n| a | b |\n|---|---|\n| 1 | 2 |\noutro | with pipe\n\nlast | line\n|---|---|",
    "table_wide": "| " + " | ".join(f"col{i}" for i in range(30)) + " |\n|" + "|".join(["---", ":--", "--:", ":-:"][i % 4] for i in range(30)) + "|\n| " + " | ".join(str(i * 1.5) for i in range(30)) + " |",
    "table_unicode": "| 任務 | 時間 |\n|:----|----:|\n| 低優先權 | １２ |\n|\u3000全形\u3000|\u00a0nbsp\u00a0|",
    "html_table": "<table>\n<tr><th>A</th><th align=\"right\">B</th></tr>\n<tr><td>1 **b**</td><td>jump:5</td></tr>\n</table>\nafter table\n\n<table><tr><td>one line</td></tr></table>\n\n<TABLE border=\"1\"><TR><TD>upper</TD></TR></TABLE > trailing text",
    "html_table_unclosed": "before\n<table>\n<tr><td>never closed</td></tr>\n\n# swallowed heading\n- swallowed",
    "html_table_bad": "<tablet>not a table</tablet>\n\n<table\n\n<table-x>dash boundary but no table tag</table-x>\n\n<table>\n</table>\n\n<table><script>x</script></table>",
    "html_table_fallback": "<table x='y\n**bold** fallback jump:5\n</table>",
    "html_table_fallback2": "<table><tr><td colspan=\"²\">int() raises</td></tr></table>",
    "html_table_inline_end": "<table><tr><td>x</td></tr></table> **tail** on same line\n<table>\n<tr><td>y</td></tr></table > tail2\nnext",
    "html_table_nested": "<table>\n<tr><td>\n<table><tr><td>inner</td></tr></table>\nstill outer?</td></tr>\n</table>",
    "raw_html": "<script>alert('x')</script>\n<b>bold</b> <i>it</i> <img src=x onerror=alert(1)>\n<div class=\"x\">div</div>\n<a href=\"javascript:x\">a</a> &amp; &lt; &#65;\n<!-- comment -->\n<style>p{color:red}</style>",
    "everything": "# Root cause\n\nThe task **Low[266]** held `mutex_a` for *too long* (see jump:1234.5 and range:1200/1300).\n\n## Evidence\n\n1. First at jump:100\n2. Second [highlight](btfhighlight:Low%5B266%5D)\n   - nested bullet\n3. Third\n\n| Metric | Value |\n|:-------|------:|\n| WCET | 12.5 ms |\n\n> Note: verify with `verify_claim`.\n\n```c\nxSemaphoreTake(m, portMAX_DELAY);\n```\n\n---\n\n```mermaid\nsequenceDiagram\nparticipant L as Low[266]\nparticipant H as High[268]\nL->>H: blocks jump:1234.5\n```\n\n<details>\n<summary>More</summary>\nhidden **body**\n</details>\n\nDone.",
    "unicode": "# 標題 🚀\n\n段落一：低優先權任務 **粗體**\n第二行\u3000全形空白\n\n- 項目一\n- 項目二\n\n１. 全形數字\n\n| 欄 | 值 |\n|---|---|\n| é | ü |",
    "ws_lines": "\u00a0\n\u3000\nline after nbsp-only lines\n\x0b\n\x1c\n\u2028\nx\u2028y\u2029z\n\x0c# formfeed heading\n\x1f- us list",
    "long_line": "x" * 5000 + " " + "word " * 500 + "\n\n" + "- " + "item " * 300,
    "many_blocks": "\n".join(f"## H{i}\n\npara {i} jump:{i}.5\n\n- a{i}\n- b{i}\n\n{i}. n\n" for i in range(40)),
    "proposal_like": "Here is my plan.\n\n```json\n{\"schema\": \"x\", \"a\": [1, 2]}\n```\n\n[next](btfnext:apply)",
    "adjacent": "# h\ntext\n# h2\n- l\ntext\n> q\ntext\n---\ntext\n```\nc\n```\ntext\n| a |\n|---|\n| 1 |\ntext\n<details>\n<summary>s</summary>\nb\n</details>\ntext\n<table><tr><td>t</td></tr></table>\ntext\ngraph TD\nA-->B\n\ntext",
    "leading_ws": "   # indented heading\n\t- tab list\n    > indented quote\n     1. indented ol\n      | a | b |\n      |---|---|\n      | 1 | 2 |\n    ```\n    indented fence keeps    spaces\n    ```",
}

NOTEBOOK_PROPOSAL = (
    "Sure.\n\n```btf-viewer-nb-proposal\n"
    "{\"schema\": \"btf-viewer-nb-proposal/1\", \"hypotheses\": [{\"statement\": \"Low blocks High\"}], "
    "\"notes\": \"check mutex\"}\n```\n"
)


# Replies that do carry a Notebook proposal (rewritten into a summary before
# the Markdown is rendered).
PROPOSALS = {
    "full": (
        "Here is the plan jump:12.5.\n\n```json\n"
        "{\"schema\": \"btf-viewer-nb-proposal/1\", \"summary\": \"  Low[266] **blocks** High[268] <b>  \", "
        "\"notes\": [\"check `mutex_a`\", \"\", \"  see jump:1234.5  \", 5, null, \"低優先權\"], "
        "\"operations\": [{\"op\": \"add_hypothesis\", \"statement\": \"x\"}, {\"op\": \"add_note\"}]}\n```\n\n"
        "- [Apply](btfnext:apply)\n- [Stats](btfstats:section/wcet)\n1. Keep this line\n> and this quote\n`\n```\n"
    ),
    "one_op": "```btf-viewer-nb-proposal\n{\"schema\": \"btf-viewer-nb-proposal/1\", \"operations\": [{\"op\": \"x\"}]}\n```",
    "no_ops": "{\"schema\": \"btf-viewer-nb-proposal/2\", \"summary\": \"Nothing to change.\"}\n\nTrailing prose | with a pipe.",
    "notes_only": "Intro\n```\n{\"schema\": \"btf-viewer-nb-proposal/1\", \"notes\": [\"only a note\"]}\n```\nOutro",
    "notes_text": "{\"schema\": \"btf-viewer-nb-proposal/1\", \"summary\": \"s\", \"notes\": \"ab c\"}",
    "ops_not_list": "{\"schema\": \"btf-viewer-nb-proposal/1\", \"summary\": 5, \"operations\": {\"a\": 1}}",
    "truncated": "```json\n{\"schema\": \"btf-viewer-nb-proposal/1\", \"summary\": \"cut off he",
    "not_proposal": "```json\n{\"schema\": \"other/1\", \"summary\": \"s\", \"operations\": []}\n```",
    "bad_json": "```json\n{\"schema\": \"btf-viewer-nb-proposal/1\", \"summary\": \"s\", }\n```",
}


def markdown_cases(env):
    sans = env["sans"]
    fold_id = env["fold_id"]
    for name, text in INLINE.items():
        yield {"id": f"inline/{name}", "kind": "inline", "in": {"text": text}}
        # ... and as a paragraph, heading, list item, quote, table cell.
        if "\n" not in text and text:
            doc = f"{text}\n\n## {text}\n\n- {text}\n\n3. {text}\n\n> {text}\n\n| {text} | x |\n|---|---|\n| y | {text} |"
            yield {"id": f"md/inline-in-blocks/{name}", "kind": "markdown",
                   "in": {"text": doc, "as_img": False, "is_dark": False, "open_folds": None, "closed_folds": None, "font": sans}}
    for name, block in SAN_TABLES.items():
        yield {"id": f"sanitize/{name}/light", "kind": "sanitize_table", "in": {"block": block, "is_dark": False}}
        yield {"id": f"sanitize/{name}/dark", "kind": "sanitize_table", "in": {"block": block, "is_dark": True}}
        yield {"id": f"md/html-table/{name}", "kind": "markdown",
               "in": {"text": "before\n" + block + "\nafter", "as_img": False, "is_dark": False,
                      "open_folds": None, "closed_folds": None, "font": sans}}
    for i, text in enumerate(UNESCAPE):
        yield {"id": f"unescape/{i}", "kind": "unescape", "in": {"text": text}}
    for name, text in HTMLPARSE.items():
        yield {"id": f"htmlparse/{name}", "kind": "htmlparse", "in": {"text": text}}
    for name, text in MD.items():
        base = {"text": text, "font": sans}
        yield {"id": f"md/{name}/export", "kind": "markdown",
               "in": dict(base, as_img=False, is_dark=False, open_folds=None, closed_folds=None)}
        yield {"id": f"md/{name}/chat-dark", "kind": "markdown",
               "in": dict(base, as_img=True, is_dark=True, open_folds=None, closed_folds=None)}
        if "<details" in text.lower():
            yield {"id": f"md/{name}/chat-light-all-open", "kind": "markdown",
                   "in": dict(base, as_img=True, is_dark=False, open_folds=["ev-subfolds-all"], closed_folds=[])}
            yield {"id": f"md/{name}/export-dark-all-open", "kind": "markdown",
                   "in": dict(base, as_img=False, is_dark=True, open_folds=["ev-subfolds-all", "x"], closed_folds=None)}
    # Fold ids: opened / closed by the user.
    t = MD["details_nested"]
    outer_body = t.split("<summary>Outer</summary>\n", 1)[1].rsplit("\n</details>\nafter outer", 1)[0]
    outer = fold_id("Outer", outer_body)
    inner_body = "inner body\n<details open>\n<summary>Innermost</summary>\ndeep\n</details>"
    inner = fold_id("Inner", inner_body)
    innermost = fold_id("Innermost", "deep")
    combos = [
        ("outer", [outer], []), ("outer+inner", [outer, inner], []), ("outer+inner-closed-innermost", [outer, inner], [innermost]),
        ("closed-wins", [outer], [outer]), ("all-but-closed", ["ev-subfolds-all"], [outer, inner, innermost]),
        ("inner-only", [inner], []), ("unknown", ["nope"], ["nope2"]),
    ]
    for label, op, cl in combos:
        for as_img in (True, False):
            yield {"id": f"md/folds/{label}/{'chat' if as_img else 'export'}", "kind": "markdown",
                   "in": {"text": t, "as_img": as_img, "is_dark": as_img, "open_folds": op, "closed_folds": cl, "font": sans}}
    t = MD["details"]
    ids = [fold_id("Title", "body text"), fold_id("Open **bold**", "- a\n- b"), fold_id("Level 2", "x"), fold_id("Level 1 jump:5", "y")]
    yield {"id": "md/folds/flat/open-closed", "kind": "markdown",
           "in": {"text": t, "as_img": True, "is_dark": True, "open_folds": [ids[0], ids[2]], "closed_folds": [ids[1], ids[3]], "font": sans}}
    yield {"id": "md/folds/flat/open-closed-export", "kind": "markdown",
           "in": {"text": t, "as_img": False, "is_dark": False, "open_folds": [ids[0], ids[2]], "closed_folds": [ids[1], ids[3]], "font": sans}}
    # Message bodies per role.
    bodies = {
        "plain": "  plain <b>text</b> & more\nsecond line jump:12.5 and jump:7\r\nthird  ",
        "md": MD["everything"],
        "empty": "",
        "blank": " \n ",
        "proposal": NOTEBOOK_PROPOSAL,
        "table": MD["table"],
        "html": MD["raw_html"],
    }
    bodies.update({f"proposal_{k}": v for k, v in PROPOSALS.items()})
    for name, text in bodies.items():
        for role in ("user", "assistant", "evidence", "tool", "system", ""):
            yield {"id": f"body/{name}/{role or 'none'}", "kind": "message_body",
                   "in": {"role": role, "text": text, "as_img": role == "evidence", "is_dark": role == "user",
                          "open_folds": None, "closed_folds": None, "font": sans}}
