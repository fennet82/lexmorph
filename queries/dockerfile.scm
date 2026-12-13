(from_instruction as: (image_alias) @def.label)
(env_pair name: (unquoted_string) @def.variable)
(env_pair value: (_) @text.string)
(arg_instruction name: (unquoted_string) @def.variable)
(expansion (variable) @name)
((param) @name.value (#match? @name.value "^--from="))
(comment) @text.comment
