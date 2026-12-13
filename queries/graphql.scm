(object_type_definition (name) @def.type)
(interface_type_definition (name) @def.type)
(input_object_type_definition (name) @def.type)
(enum_type_definition (name) @def.type)
(union_type_definition (name) @def.type)
(scalar_type_definition (name) @def.type)
(field_definition (name) @def.field)
(input_value_definition (name) @def.parameter)
(enum_value_definition (enum_value) @def.field)
(named_type (name) @name)
(field (name) @name)
(comment) @text.comment
(string_value) @text.string
; query arguments and enum values used in operations
(argument (name) @name)
(enum_value) @name
