-- 章節分卷：chapters 加 volume_name（自定義卷名如「第一卷」；空字串表示未分卷）
ALTER TABLE chapters ADD COLUMN volume_name TEXT NOT NULL DEFAULT '';
