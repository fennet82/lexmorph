variable "bla_region" {}

module "net" {
  source     = "./net"
  bla_region = var.bla_region
}
