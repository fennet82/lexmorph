class Client
  attr_reader :hello_url

  def initialize(url)
    @hello_url = url
  end
end

Client.new("x").hello_url
