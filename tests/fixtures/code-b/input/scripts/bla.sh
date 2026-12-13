#!/usr/bin/env bash
# bla deploy
BLA_HOME=/opt/bla
bla_deploy() {
  local bla_target="$1"
  echo "$BLA_HOME $bla_target"
}
bla_deploy prod
