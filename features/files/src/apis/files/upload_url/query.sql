insert into attachments (tenant_id, storage, object_key, file_name, content_type, owner_id) values ($1, $2, $3, $4, $5, $6) returning id
