Feature: Browse project tiles
  As a developer
  I want to adjust the space available for projects
  So I can switch between browsing and reading

  Scenario: Change the browsing layout
    Given a catalog of projects from two roots
    When I hide and reopen the filters and details panels
    And I switch between large, small and medium tiles
    Then the same projects are available for search
    And I can open the selected project's details

  Scenario: Copy the path of a different project
    Given I selected projects for review
    When I right-click another project and choose Copy folder path
    Then the clipboard receives that project's full path
    And my review selection stays the same

  Scenario Outline: Open the location from the keyboard
    Given I focus an available <node>
    When I press Shift+F10 and choose Open in Explorer
    Then Explorer opens the verified folder of that <node>

    Examples:
      | node          |
      | project       |
      | root          |
      | duplicate row |

  Scenario: Keep an offline location visible
    Given a saved location is unavailable
    When I open its folder menu
    Then I can copy its saved path
    But Open in Explorer is disabled

  Scenario: Prevent navigation to a replacement
    Given another directory has replaced a catalog location
    When I choose Open in Explorer
    Then the replacement stays closed

  @pa_8_1
  Scenario Outline: Clean a project from its folder menu
    Given a project in the catalog can be cleaned
    When I right-click the project and choose <action>
    Then the <action> review opens for that project alone
    And nothing is cleaned until I confirm

    Examples:
      | action     |
      | Clean      |
      | Deep clean |

  @pa_8_1
  Scenario: Locations do not offer cleanup
    Given a catalog location is listed
    When I right-click the location
    Then neither Clean nor Deep clean is offered
