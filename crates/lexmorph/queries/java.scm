(class_declaration name: (identifier) @def.type)
(interface_declaration name: (identifier) @def.type)
(enum_declaration name: (identifier) @def.type)
(record_declaration name: (identifier) @def.type)
(annotation_type_declaration name: (identifier) @def.type)
(method_declaration name: (identifier) @def.function)
(formal_parameter name: (identifier) @def.parameter)
(field_declaration declarator: (variable_declarator name: (identifier) @def.field))
(local_variable_declaration declarator: (variable_declarator name: (identifier) @def.variable))
(enum_constant name: (identifier) @def.field)
(labeled_statement (identifier) @def.label)
(package_declaration (_) @import)
(import_declaration (_) @import)
[(identifier) (type_identifier)] @name
(string_fragment) @text.string
(line_comment) @text.comment
(block_comment) @text.comment
