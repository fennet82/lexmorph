(class_declaration name: (type_identifier) @def.type)
(protocol_declaration name: (type_identifier) @def.type)
(function_declaration name: (simple_identifier) @def.function)
(parameter name: (simple_identifier) @def.parameter)
(property_declaration name: (pattern bound_identifier: (simple_identifier) @def.field))
(import_declaration) @import
[(simple_identifier) (type_identifier)] @name
(comment) @text.comment
(multiline_comment) @text.comment
(line_str_text) @text.string
