update template_variables set name = $3, type = $4, test_value = $5 where tenant_id = $1 and id = $2 returning id, name, type as kind, test_value
