# Prints the changelog's notes for `version` (a "## 0.17.1" section). When
# `since` names an earlier version the changelog has, the sections after it
# up to `version` are printed too, each under its heading, newest first.
/^## / {
  v = substr($0, 4)
  sub(/[ \t].*$/, "", v)
  if (v == version) taking = 1
  if (v == since) { taking = 0; found = 1 }
  if (taking) { n++; head[n] = v; body[n] = "" }
  next
}
taking { body[n] = body[n] $0 "\n" }
END {
  if (n == 0) exit
  if (!found || n == 1) { printf "%s", trim(body[1]); exit }
  print "Everything since " since ", the last published version:"
  for (i = 1; i <= n; i++) { print ""; print "## " head[i]; print ""; printf "%s", trim(body[i]) }
}
function trim(text) {
  sub(/^\n+/, "", text)
  sub(/\n+$/, "\n", text)
  return text
}
