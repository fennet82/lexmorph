(class_declaration name: (identifier) @def.type)
(interface_declaration name: (identifier) @def.type)
(struct_declaration name: (identifier) @def.type)
(enum_declaration name: (identifier) @def.type)
(record_declaration name: (identifier) @def.type)
(method_declaration name: (identifier) @def.function)
(parameter name: (identifier) @def.parameter)
(field_declaration (variable_declaration (variable_declarator name: (identifier) @def.field)))
(property_declaration name: (identifier) @def.field)
(local_declaration_statement (variable_declaration (variable_declarator name: (identifier) @def.variable)))
(enum_member_declaration name: (identifier) @def.field)
(using_directive (_) @import)
(namespace_declaration name: (_) @import)
(file_scoped_namespace_declaration name: (_) @import)
(identifier) @name
(string_literal_content) @text.string
(comment) @text.comment
