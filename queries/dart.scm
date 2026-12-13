(class_declaration name: (identifier) @def.type)
(enum_declaration name: (identifier) @def.type)
(function_signature name: (identifier) @def.function)
(formal_parameter name: (identifier) @def.parameter)
(initialized_identifier name: (identifier) @def.variable)
((uri (string_literal) @import) (#match? @import "^.(package|dart):"))
((uri (string_literal) @include) (#not-match? @include "^.(package|dart):"))
[(identifier) (type_identifier)] @name
(comment) @text.comment
(string_literal) @text.string
