variable "hello_region" {}

module "net" {
  source     = "./net"
  hello_region = var.hello_region
}
