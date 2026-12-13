(class_declaration name: (name) @def.type)
(interface_declaration name: (name) @def.type)
(trait_declaration name: (name) @def.type)
(enum_declaration name: (name) @def.type)
(function_definition name: (name) @def.function)
(method_declaration name: (name) @def.function)
(property_element name: (variable_name (name) @def.field))
(property_promotion_parameter name: (variable_name (name) @def.field))
(simple_parameter name: (variable_name (name) @def.parameter))
(assignment_expression left: (variable_name (name) @def.variable))
(namespace_definition) @import
(namespace_use_declaration) @import
(name) @name
(comment) @text.comment
(string_content) @text.string
