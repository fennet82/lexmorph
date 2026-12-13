# bla bucket
variable "bla_region" {}

resource "aws_s3_bucket" "bla_assets" {
  bucket = var.bla_region
}

output "bla_arn" {
  value = aws_s3_bucket.bla_assets.arn
}
