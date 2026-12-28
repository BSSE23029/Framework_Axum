insert into attachments (tenant_id, storage, object_key, file_name, content_type, owner_id, size_bytes, status, uploaded_at)
values ($1, $2, $3, $4, $5, $6, $7, 'uploaded', now()) returning id
