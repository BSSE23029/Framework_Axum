insert into departments (tenant_id, name, attributes) values ($1, $2, $3) returning id, name, attributes
