require "bla_core"

# hello client
class HelloClient
  def initialize(hello_url)
    @hello_url = hello_url
  end

  def hello_ping
    @hello_url
  end
end
