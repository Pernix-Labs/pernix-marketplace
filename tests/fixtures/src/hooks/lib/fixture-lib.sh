# Fixture shared hook library, copied into every emitting plugin's hooks/lib/.
fixture_lib_marker() {
  printf 'FIXTURE CONTEXT (%s): sprint context line\n' "${1:-unknown}"
}
