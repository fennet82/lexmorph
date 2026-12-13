(class_declaration name: (identifier) @def.type)
(object_declaration name: (identifier) @def.type)
(function_declaration name: (identifier) @def.function)
(class_parameter (identifier) @def.field)
(parameter (identifier) @def.parameter)
(property_declaration (variable_declaration (identifier) @def.variable))
(package_header) @import
(import) @import
(identifier) @name
(line_comment) @text.comment
(block_comment) @text.comment
(string_content) @text.string
