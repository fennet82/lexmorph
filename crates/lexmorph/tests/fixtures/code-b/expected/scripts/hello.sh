#!/usr/bin/env bash
# hello deploy
HELLO_HOME=/opt/bla
hello_deploy() {
  local hello_target="$1"
  echo "$HELLO_HOME $hello_target"
}
hello_deploy prod
