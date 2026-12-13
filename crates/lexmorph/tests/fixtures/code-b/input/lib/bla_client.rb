require "bla_core"

# bla client
class BlaClient
  def initialize(bla_url)
    @bla_url = bla_url
  end

  def bla_ping
    @bla_url
  end
end
