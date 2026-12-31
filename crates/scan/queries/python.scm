(function_definition name: (identifier) @def.function)
(class_definition name: (identifier) @def.type)
(parameters (identifier) @def.parameter)
(default_parameter name: (identifier) @def.parameter)
(typed_parameter (identifier) @def.parameter)
(typed_default_parameter name: (identifier) @def.parameter)
(lambda_parameters (identifier) @def.parameter)
(assignment left: (identifier) @def.variable)
(assignment left: (attribute attribute: (identifier) @def.field))
(import_statement) @import
(import_from_statement module_name: (_) @import)
(identifier) @name
(string_content) @text.string
(comment) @text.comment

; Names bound by a library (non-relative) import: members reached through them are not renamed.
(import_statement name: (dotted_name . (identifier) @external) @external.from)
(import_statement name: (aliased_import name: (dotted_name) @external.from alias: (identifier) @external))
(import_from_statement module_name: (dotted_name) @external.from name: (dotted_name . (identifier) @external))
(import_from_statement module_name: (dotted_name) @external.from name: (aliased_import alias: (identifier) @external))
(import_from_statement module_name: (dotted_name) @external.from name: (aliased_import name: (dotted_name . (identifier) @external.name)))
; an imported name can be a module, which keeps its file's name
(import_from_statement module_name: (_) @external.from name: (dotted_name . (identifier) @import.bound))
(import_from_statement module_name: (_) @external.from name: (aliased_import name: (dotted_name . (identifier) @import.module)))
