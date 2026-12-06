#!/bin/sh
# pre-tool-guard: deny file edits and Bash writes under .pernix/ (design DD1-DD5) and git pushes to the pernix branch (Q6). One jq program, no quote char inside.
PROG='
def deny($r): {decision: "deny", reason: $r};
def arg($k): .args | if type == "object" then .[$k] else null end;
def bs: gsub("\\\\"; "/");
def assign: test("^[A-Za-z_][A-Za-z0-9_]*=");
def sep: "[/\\\\\\s()`;|&<>=\u0027\"{},]";
def named: (if assign then sub("^[A-Za-z_][A-Za-z0-9_]*="; "") else . end)
  | [splits(sep)] | any(ascii_downcase == ".pernix");
def rest: if length > 0 and (.[0] | assign) then .[1:] | rest else . end;
def ispernix: . == "pernix" or . == "pernixd" or . == "$PERNIX_BIN" or . == "${PERNIX_BIN}"
  or endswith("/pernix") or endswith("/pernixd");
def gitsub: IN("log", "show", "diff", "status", "blame");
def wflag: . == "--output" or startswith("--output=") or . == "--pre" or startswith("--pre=");
def allowed: rest as $w | ($w | length) > 0 and ((.[0] | assign) | not) and ($w | any(wflag) | not) and (
  ($w[0] | IN("cat", "head", "tail", "ls", "wc", "grep", "rg"))
  or ($w[0] == "git" and ((($w[1] // "") | gitsub) or ($w[1] == "-C" and (($w[3] // "") | gitsub)))));
def globhit: split("*") as $p | ($p | length) == 2
  and (["pernix", "refs/heads/pernix"] | any(startswith($p[0]) and endswith($p[1]) and length >= ($p | add | length)));
def pushref: ltrimstr("+") | . == "pernix" or . == "refs/heads/pernix" or endswith(":pernix")
  or endswith(":refs/heads/pernix") or . == "--all" or . == "--mirror" or (split(":") | last | globhit);
def gopts: if length == 0 then . elif .[0] | IN("-c", "-C", "--git-dir", "--work-tree") then .[2:] | gopts
  elif .[0] | startswith("--git-dir=") or startswith("--work-tree=") then .[1:] | gopts else . end;
def pushes: rest as $w | $w[0] == "git" and ($w[1:] | gopts | .[0] == "push" and (.[1:] | any(pushref)));

def norm($cwd): bs as $p
  | (if ($p | startswith("/")) or ($p | test("^[A-Za-z]:/")) then $p
     elif $cwd != "" then ($cwd | bs) + "/" + $p else $p end) as $f
  | ($f | split("/") | reduce .[] as $s ([];
      if $s == "" or $s == "." then . elif $s == ".." then .[:-1] else . + [$s] end)) as $k
  | {p: ((if ($f | startswith("/")) then "/" else "" end) + ($k | join("/"))),
     g: ($k | any(ascii_downcase == ".pernix"))};
def shown: gsub("[[:cntrl:]]"; "?") | if length > 149 then "..." + .[length - 146:] else . end;

def addc($s): .word = ((.word // "") + $s);
def endw: if .word != null then .stage += [.word]
  | (if .want then .targets += [.word] | .want = false else . end) | .word = null else . end;
def ends: endw | (if (.stage | length) > 0 then .stages += [.stage] else . end) | .stage = [];
def lex: explode as $cs
  | reduce range(0; $cs | length) as $i (
      {st: "n", esc: false, cmt: false, op: false, word: null, stage: [], stages: [], targets: [],
       want: false, redir: false, sub: false, bad: false};
      $cs[$i] as $c | ([$c] | implode) as $s | $cs[$i + 1] as $nx
      | (if $i > 0 then $cs[$i - 1] else null end) as $pv
      | if .cmt then (if $c == 10 then .cmt = false | ends else . end)
        elif .esc then .esc = false | (if $c == 10 then . else addc($s) end)
        elif .st == "sq" then (if $c == 39 then .st = "n" else addc($s) end)
        elif .st == "dq" then
          if $c == 34 then .st = "n"
          elif $c == 92 then .esc = true
          elif $c == 96 or ($c == 40 and $pv == 36) then .sub = true | addc($s)
          else addc($s) end
        elif $c == 62 or $c == 60 or ($c == 38 and (.op or $nx == 62)) then
          endw | .redir = true | .want = true | .op = true
        else .op = false
          | if $c == 32 or $c == 9 then endw
            elif $c == 39 then .st = "sq" | .word = (.word // "")
            elif $c == 34 then .st = "dq" | .word = (.word // "")
            elif $c == 92 then .esc = true
            elif $c == 124 or $c == 38 or $c == 59 or $c == 10 then ends
            elif $c == 40 or $c == 41 or $c == 96 then endw | .sub = true
            elif $c == 35 and .word == null then .cmt = true
            else addc($s) end
        end)
  | (if .st != "n" or .esc then .bad = true else . end) | ends;

def bash_reason: "pernix: this command names .pernix/, which only the Pernix daemon writes. Only cat, head, tail, ls, wc, grep, rg and git log/show/diff/status/blame may name it; change items with pernix commands.";

((.cwd | strings) // "") as $cwd
| if (.tool | IN("Edit", "Write", "MultiEdit")) then
    arg("file_path") | strings | norm($cwd) | select(.g)
    | deny("pernix: \(.p | shown) is under .pernix/, which only the Pernix daemon writes. Use pernix commands instead: pernix doc upload, pernix item edit, pernix thread reply.")
  elif .tool == "Bash" then
    arg("command") | strings | . as $t | lex as $l | ($l.stages | add // []) as $words
    | (if $l.bad then $t | test("(^|" + sep + ")\\.pernix($|" + sep + ")"; "i")
       else $words | any(named) end) as $names
    | if ($l.stages | any(pushes)) then deny("pernix: pushes to the pernix branch go through pernixd.")
      elif ($names | not) then empty
      elif ($l.targets | any(named)) then deny(bash_reason)
      elif $l.sub then deny(bash_reason)
      elif ($l.stages | length > 0 and all(rest | (.[0] // "") | ispernix)) then empty
      elif $l.bad or $l.redir or ($words | any(. == "eval" or . == "xargs")) then deny(bash_reason)
      elif ($l.stages | all(allowed)) then empty
      else deny(bash_reason) end
  else empty end
'
exec jq -c "$PROG"
