((block (identifier) @_b . (string_lit (template_literal) @def.variable))
  (#any-of? @_b "variable" "output" "module"))
((block (identifier) @_b (string_lit) . (string_lit (template_literal) @def.variable))
  (#any-of? @_b "resource" "data"))
((block (identifier) @_b (body (attribute (identifier) @def.variable)))
  (#eq? @_b "locals"))
(variable_expr (identifier) @name)
(get_attr (identifier) @name)
(comment) @text.comment
(template_literal) @text.string
; module inputs and .tfvars assignments set the variables of the same name
((block (identifier) @_b (body (attribute (identifier) @name))) (#eq? @_b "module"))
(config_file (body (attribute (identifier) @name)))
