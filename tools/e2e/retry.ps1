# Windows itself (its virus scanner, the search index) opens files for a moment
# after they are written; what needs them meanwhile has to try again.
function Retry([scriptblock] $Do) {
    for ($i = 0; ; $i++) {
        try { return & $Do } catch { if ($i -ge 200) { throw } }
        Start-Sleep -Milliseconds 10
    }
}
