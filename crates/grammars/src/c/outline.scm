(preproc_def
  "#define" @context
  name: (_) @name) @item

(preproc_function_def
  "#define" @context
  name: (_) @name
  parameters: (preproc_params
    "(" @context
    ")" @context)) @item

(struct_specifier
  "struct" @context
  name: (_) @name
  body: (field_declaration_list)) @item

(struct_specifier
  "struct" @name
  !name
  body: (field_declaration_list)) @item

(union_specifier
  "union" @context
  name: (_) @name
  body: (field_declaration_list)) @item

(union_specifier
  "union" @name
  !name
  body: (field_declaration_list)) @item

(enum_specifier
  "enum" @context
  name: (_) @name
  body: (enumerator_list)) @item

(enum_specifier
  "enum" @name
  !name
  body: (enumerator_list)) @item

(enumerator
  name: (_) @name) @item

(field_declaration
  (type_qualifier)* @context
  type: (_) @context
  declarator: [
    (field_identifier) @name
    (pointer_declarator
      "*" @context
      declarator: (field_identifier) @name)
    (pointer_declarator
      "*" @context
      declarator: (pointer_declarator
        "*" @context
        declarator: (field_identifier) @name))
    (pointer_declarator
      "*" @context
      declarator: (pointer_declarator
        "*" @context
        declarator: (pointer_declarator
          "*" @context
          declarator: (field_identifier) @name)))
    (array_declarator
      declarator: (field_identifier) @name)
    (array_declarator
      declarator: (array_declarator
        declarator: (field_identifier) @name))
    (array_declarator
      declarator: (pointer_declarator
        "*" @context
        declarator: (field_identifier) @name))
    (pointer_declarator
      "*" @context
      declarator: (array_declarator
        declarator: (field_identifier) @name))
    (function_declarator
      declarator: (parenthesized_declarator
        (pointer_declarator
          "*" @context
          declarator: (field_identifier) @name))
      parameters: (parameter_list
        "(" @context
        ")" @context))
    (pointer_declarator
      "*" @context
      declarator: (function_declarator
        declarator: (parenthesized_declarator
          (pointer_declarator
            "*" @context
            declarator: (field_identifier) @name))
        parameters: (parameter_list
          "(" @context
          ")" @context)))
    (function_declarator
      declarator: (parenthesized_declarator
        (pointer_declarator
          "*" @context
          declarator: (array_declarator
            declarator: (field_identifier) @name)))
      parameters: (parameter_list
        "(" @context
        ")" @context))
  ] @item)

(type_definition
  "typedef" @context
  declarator: (_) @name) @item

(translation_unit
  (declaration
    (storage_class_specifier)* @context
    (type_qualifier)* @context
    type: (_) @context
    declarator: [
      (identifier) @name
      (pointer_declarator
        "*" @context
        declarator: (identifier) @name)
      (pointer_declarator
        "*" @context
        declarator: (pointer_declarator
          "*" @context
          declarator: (identifier) @name))
      (array_declarator
        declarator: (identifier) @name)
      (array_declarator
        declarator: (array_declarator
          declarator: (identifier) @name))
      (array_declarator
        declarator: (pointer_declarator
          "*" @context
          declarator: (identifier) @name))
      (pointer_declarator
        "*" @context
        declarator: (array_declarator
          declarator: (identifier) @name))
      (init_declarator
        declarator: [
          (identifier) @name
          (pointer_declarator
            "*" @context
            declarator: (identifier) @name)
          (pointer_declarator
            "*" @context
            declarator: (pointer_declarator
              "*" @context
              declarator: (identifier) @name))
          (array_declarator
            declarator: (identifier) @name)
          (array_declarator
            declarator: (array_declarator
              declarator: (identifier) @name))
          (array_declarator
            declarator: (pointer_declarator
              "*" @context
              declarator: (identifier) @name))
          (pointer_declarator
            "*" @context
            declarator: (array_declarator
              declarator: (identifier) @name))
          (function_declarator
            declarator: (parenthesized_declarator
              (pointer_declarator
                "*" @context
                declarator: (identifier) @name))
            parameters: (parameter_list
              "(" @context
              ")" @context))
        ])
    ] @item))

(declaration
  (type_qualifier)? @context
  type: (_)? @context
  declarator: [
    (function_declarator
      declarator: (_) @name
      parameters: (parameter_list
        "(" @context
        ")" @context))
    (pointer_declarator
      "*" @context
      declarator: (function_declarator
        declarator: (_) @name
        parameters: (parameter_list
          "(" @context
          ")" @context)))
    (pointer_declarator
      "*" @context
      declarator: (pointer_declarator
        "*" @context
        declarator: (function_declarator
          declarator: (_) @name
          parameters: (parameter_list
            "(" @context
            ")" @context))))
  ]) @item

(function_definition
  (type_qualifier)? @context
  type: (_)? @context
  declarator: [
    (function_declarator
      declarator: (_) @name
      parameters: (parameter_list
        "(" @context
        ")" @context))
    (pointer_declarator
      "*" @context
      declarator: (function_declarator
        declarator: (_) @name
        parameters: (parameter_list
          "(" @context
          ")" @context)))
    (pointer_declarator
      "*" @context
      declarator: (pointer_declarator
        "*" @context
        declarator: (function_declarator
          declarator: (_) @name
          parameters: (parameter_list
            "(" @context
            ")" @context))))
  ]) @item

(comment) @annotation
