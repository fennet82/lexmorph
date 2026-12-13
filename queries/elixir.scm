((call target: (identifier) @_d (arguments (alias) @def.type)) (#eq? @_d "defmodule"))
((call target: (identifier) @_d (arguments (call target: (identifier) @def.function)))
  (#any-of? @_d "def" "defp" "defmacro"))
((call target: (identifier) @_d (arguments (identifier) @def.function))
  (#any-of? @_d "def" "defp" "defmacro"))
((call target: (identifier) @_d (arguments (call (arguments (identifier) @def.parameter))))
  (#any-of? @_d "def" "defp" "defmacro"))
((call target: (identifier) @_d (arguments (alias) @import))
  (#any-of? @_d "alias" "import" "use" "require"))
[(identifier) (alias)] @name
(comment) @text.comment
(quoted_content) @text.string
