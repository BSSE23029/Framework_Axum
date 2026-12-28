insert into template_variables (tenant_id, name, type, test_value) values ($1, $2, $3, $4) returning id, name, type as kind, test_value
