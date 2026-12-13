; stage names: `AS build` defines, `FROM build` / `--from=build` use
(from_instruction as: (image_alias) @def.label)
(from_instruction (image_spec name: (image_name) @name))
((param) @name.value (#match? @name.value "^--from="))
; ENV/ARG names are process environment: data, never linked to code identifiers
(env_pair name: (unquoted_string) @text.field)
(arg_instruction name: (unquoted_string) @text.field)
(expansion (variable) @text.field)
(env_pair value: (_) @text.string)
(comment) @text.comment
