# hello bucket
variable "hello_region" {}

resource "aws_s3_bucket" "hello_assets" {
  bucket = var.hello_region
}

output "hello_arn" {
  value = aws_s3_bucket.hello_assets.arn
}
